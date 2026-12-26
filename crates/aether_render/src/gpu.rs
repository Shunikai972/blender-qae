//! Headless Vulkan path for affine transforms of world-space point buffers.
use wgpu::util::DeviceExt;

const TRANSFORM: &str = r#"
struct Batch {
    row0: vec4<f32>,
    row1: vec4<f32>,
    row2: vec4<f32>,
    positions: array<vec4<f32>>,
};
@group(0) @binding(0) var<storage, read_write> batch: Batch;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= arrayLength(&batch.positions) { return; }
    let p = batch.positions[id.x];
    batch.positions[id.x] = vec4<f32>(dot(batch.row0,p), dot(batch.row1,p), dot(batch.row2,p),1.);
}
"#;

pub mod compositor;
pub mod cryptomatte;
pub mod denoise;
pub mod env_ibl;
pub mod irradiance_volume;
pub mod pathtrace;
pub mod sparse_points;
pub mod sparse_vdb;
pub mod ssgi;
pub mod ssr;
pub mod viewport;
pub mod volumetrics;

fn vulkan_device() -> Result<(wgpu::Device, wgpu::Queue, String), String> {
    // Concurrent adapter enumeration can transiently yield no adapters on Windows.
    // Share the device and queue, not the command encoders or readback buffers.
    // Failed initializations are not cached so a later call can recover.
    type Context = (wgpu::Device, wgpu::Queue, String);
    static GPU: std::sync::Mutex<Option<Context>> = std::sync::Mutex::new(None);
    let mut shared = GPU.lock().map_err(|_| "Vulkan initialization interrupted")?;
    if let Some(context) = shared.as_ref() {
        return Ok(context.clone());
    }
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
        .ok_or("Vulkan adapter unavailable")?;
    let info = adapter.get_info();
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default(), None))
            .map_err(|e| e.to_string())?;
    let context = (device, queue, format!("{} ({:?})", info.name, info.device_type));
    *shared = Some(context.clone());
    Ok(context)
}

/// Serialize concurrent submissions/readbacks on the shared `vulkan_device()` queue so AMDVLK
/// Windows cannot race staging writes, buffer clears, or map/unmap calls across threads.
pub(crate) fn vulkan_submit_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn cached_compute_pipeline(
    cache: &'static std::sync::OnceLock<wgpu::ComputePipeline>,
    device: &wgpu::Device,
    label: &'static str,
    wgsl: &'static str,
) -> &'static wgpu::ComputePipeline {
    cache.get_or_init(|| {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(wgsl.into()),
        });
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(label),
            layout: None,
            module: &shader,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        })
    })
}

pub struct VulkanTransform {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    pub adapter_name: String,
}

impl VulkanTransform {
    pub fn new() -> Result<Self, String> {
        let (device, queue, adapter_name) = vulkan_device()?;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Aether transform"),
            source: wgpu::ShaderSource::Wgsl(TRANSFORM.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Transform points"),
            layout: None,
            module: &shader,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        Ok(Self {
            device,
            queue,
            pipeline,
            adapter_name,
        })
    }

    pub fn transform(&self, points: &[[f32; 3]], matrix: [[f32; 4]; 3]) -> Result<Vec<[f32; 3]>, String> {
        if points.is_empty() {
            return Ok(vec![]);
        }
        if points.len() > 4_000_000 {
            return Err("Point batch too large".into());
        }
        let mut bytes = Vec::with_capacity(48 + 16 * points.len());
        for v in matrix.into_iter().flatten() {
            bytes.extend(v.to_le_bytes());
        }
        for &[x, y, z] in points {
            for v in [x, y, z, 1.] {
                bytes.extend(v.to_le_bytes());
            }
        }
        let size = points.len() as u64 * 16;
        let storage = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Geometry"),
            contents: &bytes,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        });
        let read = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Readback"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: storage.as_entire_binding(),
            }],
        });
        let mut cmd = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = cmd.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.dispatch_workgroups(points.len().div_ceil(64) as u32, 1, 1);
        }
        cmd.copy_buffer_to_buffer(&storage, 48, &read, 0, size);
        self.queue.submit([cmd.finish()]);
        let slice = read.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
        let result = slice
            .get_mapped_range()
            .chunks_exact(16)
            .map(|p| std::array::from_fn(|i| f32::from_le_bytes(p[i * 4..i * 4 + 4].try_into().unwrap())))
            .collect();
        read.unmap();
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn vulkan_multiple_workgroups() {
        let gpu = super::VulkanTransform::new().unwrap();
        println!("{}", gpu.adapter_name);
        let p = vec![[1., 2., 3.]; 129];
        let q = gpu
            .transform(&p, [[0., -2., 0., 1.], [1., 0., 0., -2.], [0., 0., 3., 1.]])
            .unwrap();
        assert_eq!(q, vec![[-3., -1., 10.]; 129]);
    }
}
