import {decode} from '@shelacek/ubjson';
import {parseReplay} from './parse/parser';
self.onmessage=({data})=>{try{const parsed=parseReplay(decode(data,{useTypedArrays:true}));if(!parsed.frames[123])throw new Error('No gameplay frames in this replay.');for(let i=123;i<parsed.frames.length;i++)if(!parsed.frames[i]?.players?.some(p=>p?.state))throw new Error('Replay has missing frames. Use Game preview instead.');self.postMessage({data:parsed});}catch(e){self.postMessage({error:e instanceof Error?e.message:String(e)});}};
