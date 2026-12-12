import {customElement} from 'solid-element';
import {For, Show, ErrorBoundary, createSignal} from 'solid-js';
import {Camera} from './components/viewer/Camera';
import {Stage} from './components/viewer/Stage';
import {Players} from './components/viewer/Player';
import {HUD} from './components/viewer/HUD';
import {Item} from './components/viewer/Item';
import {replayStore,setReplayData,clearReplayData,jump,pause} from './state/replayStore';
import {fetchAnimations,clearAnimations} from './viewer/animationCache';
import {access} from './state/accessor';
customElement('fast-replay',{},(_props,{element})=>{
 const el=element as any;const [ready,setReady]=createSignal(false);
 let parseTimer:ReturnType<typeof setTimeout>|undefined,resetBoundary:(()=>void)|undefined;
 let version=0,worker:Worker|undefined,rejectPending:((e:Error)=>void)|undefined;
 const fail=(e:unknown)=>{el.dispatchEvent(new CustomEvent('preview-error',{detail:e instanceof Error?e.message:String(e)}));};
 el.cancel=()=>{version++;clearTimeout(parseTimer);worker?.terminate();worker=undefined;rejectPending?.(new Error('Preview load cancelled.'));rejectPending=undefined;pause();};
 el.load=async(bytes:Uint8Array,start:number,end:number)=>{
  el.cancel();const gen=version;setReady(false);resetBoundary?.();
  const data:any=await new Promise((resolve,reject)=>{
   rejectPending=reject;
   const active=new Worker(new URL('/vendor/slippi-viewer/parser.js',document.baseURI));worker=active;
   const timer=parseTimer=setTimeout(()=>{active.terminate();reject(new Error('Preview parsing timed out.'));},45000);
   active.onmessage=({data})=>{clearTimeout(timer);active.terminate();worker=undefined;rejectPending=undefined;data.error?reject(new Error(data.error)):resolve(data.data);};
   active.onerror=e=>{clearTimeout(timer);active.terminate();worker=undefined;rejectPending=undefined;reject(new Error(e.message));};
   active.postMessage(bytes.buffer,[bytes.buffer]);
  });
  if(gen!==version)throw new Error('Preview load cancelled.');
  if(![2,3,8,28,31,32].includes(data.settings.stageId))throw new Error('The fast preview only supports the six tournament stages.');
  if(end+123>data.frames.length)throw new Error('Preview frame range does not match this replay. Use Game preview.');
  const characters=new Set<number>(data.settings.playerSettings.filter(Boolean).map((p:any)=>p.externalCharacterId));
  if(characters.has(18)||characters.has(19)){characters.add(18);characters.add(19);}
  await Promise.all([...characters].map(fetchAnimations));
  if(gen!==version)throw new Error('Preview load cancelled.');
  setReplayData(data);jump(start+123);setReady(true);
  return {start:0,end:data.frames.length-123};
 };
 el.unload=()=>{el.cancel();setReady(false);clearReplayData();clearAnimations();};
 el.seek=(frame:number)=>{if(replayStore.replayData)jump(Math.max(123,Math.min(replayStore.replayData.frames.length-1,Math.round(frame)+123)));};
 el.snapshot=()=>({frame:replayStore.frame-123,players:replayStore.renderDatas.map(p=>({x:p.playerState.xPosition,y:p.playerState.yPosition,port:p.playerSettings.port,path:!!p.path}))});
 return <><link rel="stylesheet" href={new URL('/vendor/slippi-viewer/viewer.css',document.baseURI).href}/><ErrorBoundary fallback={(e,reset)=>{resetBoundary=reset;fail(e);return <div>Fast preview unavailable. Switch to Game preview.</div>;}}><Show when={ready()}><svg class="clip-svg" viewBox="-365 -300 730 600" aria-label="Simplified replay preview"><g class="-scale-y-100"><Camera><Stage/><Players/><For each={access('currentFrame')?.items??[]}>{item=><Item item={item}/>}</For></Camera><HUD/></g></svg></Show></ErrorBoundary></>;
});
