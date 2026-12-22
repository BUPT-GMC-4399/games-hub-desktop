// Run after building the bundled game. Synthetic loopback, no microphone or system input.
const {createSocket}=require('node:dgram');
const {spawn}=require('node:child_process');
const {randomUUID}=require('node:crypto');
const path=require('node:path');
const socket=createSocket('udp4'), token=randomUUID();
let count=0;
socket.on('message',(raw,from)=>{
  const {token:provided,input}=JSON.parse(raw);
  if(provided!==token||!Number.isFinite(input.pose.yaw))return;
  count++;
  const {pose:p,pulse,seq}=input;
  const msg={id:0,seq,voice:true,spatial:true,players:[[0,p.x,p.y,p.z,p.yaw,pulse],[1,4,0,-2,90,0]]};
  socket.send(JSON.stringify(msg),from.port,'127.0.0.1');
});
socket.bind(0,'127.0.0.1',()=>{
  const proc=spawn(path.resolve(__dirname,'../../target/release/echo-bay.exe'),['--probe'],{
    windowsHide:true,stdio:['ignore','ignore','inherit'],env:{...process.env,GAMES_HUB_PORT:socket.address().port,GAMES_HUB_TOKEN:token}
  });
  proc.on('error',e=>{socket.close();throw e});
  proc.on('exit',code=>{socket.close();console.log('Hidden WebView2 probe:',code,'frames:',count);if(code!==0||!count)process.exitCode=1});
});
