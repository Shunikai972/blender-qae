use aether_core::AetherError;
use serde_json::{json,Value};
use std::{io::{Read,Write},net::{TcpStream,SocketAddr},time::Duration};
const MAX_REQUEST:usize=1024*1024;
const MAX_RESPONSE:usize=8*1024*1024;
fn invalid(s:impl Into<String>)->AetherError{AetherError::InvalidInput(s.into())}
fn bridge(s:impl Into<String>)->AetherError{AetherError::BridgeError(s.into())}
/// An explicitly connected token-authenticated local Blender add-on. Never print token.
pub struct LivePerception { port:u16,token:String,session_id:String,allow_repair:bool }
impl LivePerception {
    pub fn connect(port:u16,token:String)->Result<Self,AetherError>{
        if port==0||!(20..=128).contains(&token.len())||!token.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'-'||c==b'_'){return Err(invalid("invalid local bridge connection"));}
        let mut s=Self{port,token,session_id:String::new(),allow_repair:false};
        let ping=s.request(&json!({"method":"ping"}))?;
        s.session_id=ping.get("session_id").and_then(Value::as_str).filter(|v|!v.is_empty()).ok_or_else(||bridge("missing Blender session id"))?.to_owned();
        s.allow_repair=ping.get("allow_repair").and_then(Value::as_bool).ok_or_else(||bridge("missing Blender repair flag"))?;
        Ok(s)
    }
    pub fn id(&self)->&str{&self.session_id}
    pub fn may_repair(&self)->bool{self.allow_repair}
    pub fn capture(&self,expected:&str,requests:&Value)->Result<Value,AetherError>{
        if expected!=self.session_id{return Err(invalid("stale live session"));}
        self.request(&json!({"method":"capture","session_id":self.session_id,"requests":requests}))
    }
    pub fn repair(&self,expected:&str,params:&Value)->Result<Value,AetherError>{
        if expected!=self.session_id||!self.allow_repair{return Err(invalid("repair disabled or stale live session"));}
        let method=match params.get("kind").and_then(Value::as_str){None|Some("vertex")=>"repair.move_source_vertices",Some("strand")=>"repair.move_source_strands",Some("material_socket")=>"repair.set_material_socket",Some("component")=>"repair.move_component",Some("image_pixels")=>"repair.edit_image_pixels",Some("shape_key")=>"repair.edit_shape_key",Some("particle_settings")=>"repair.particle_settings",_=>return Err(invalid("unsupported repair kind"))};
        self.request(&json!({"method":method,"session_id":self.session_id,"params":params}))
    }
    fn request(&self,body:&Value)->Result<Value,AetherError>{
        let data=serde_json::to_vec(body).map_err(|e|invalid(e.to_string()))?;
        if data.len()>MAX_REQUEST{return Err(invalid("request too large"));}
        let addr=SocketAddr::from(([127,0,0,1],self.port));
        let mut conn=TcpStream::connect_timeout(&addr,Duration::from_secs(3)).map_err(|e|bridge(format!("local Blender: {e}")))?;
        conn.set_read_timeout(Some(Duration::from_secs(30))).map_err(|e|bridge(e.to_string()))?;
        conn.set_write_timeout(Some(Duration::from_secs(4))).map_err(|e|bridge(e.to_string()))?;
        let header=format!("POST /aether/v1 HTTP/1.0\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",self.port,self.token,data.len());
        conn.write_all(header.as_bytes()).and_then(|_|conn.write_all(&data)).map_err(|e|bridge(format!("local request: {e}")))?;
        let mut raw=Vec::new();
        conn.take((MAX_RESPONSE+8192+1) as u64).read_to_end(&mut raw).map_err(|_|bridge("local response timeout; outcome may be unknown, re-inspect before retry"))?;
        let end=raw.windows(4).position(|w|w==b"\r\n\r\n").ok_or_else(||bridge("invalid local HTTP response"))?;
        if end>8192||raw.len()-end-4>MAX_RESPONSE{return Err(bridge("response cap exceeded"));}
        let headers=std::str::from_utf8(&raw[..end]).map_err(|_|bridge("invalid HTTP header"))?;
        let status=headers.lines().next().and_then(|l|l.split_whitespace().nth(1)).ok_or_else(||bridge("missing HTTP status"))?;
        if status!="200"{return Err(bridge(format!("local Blender HTTP status {status}")));}
        let reply:Value=serde_json::from_slice(&raw[end+4..]).map_err(|e|bridge(format!("local response JSON: {e}")))?;
        if reply.get("ok").and_then(Value::as_bool)!=Some(true){return Err(invalid(reply.get("error").and_then(Value::as_str).unwrap_or("live command refused")));}
        reply.get("result").cloned().ok_or_else(||bridge("missing result"))
    }
}
