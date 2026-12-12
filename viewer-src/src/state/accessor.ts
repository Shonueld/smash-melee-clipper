import { replayStore } from "./replayStore";
export function access(attribute: string): any {
 const data=replayStore.replayData;
 if(attribute==='settings')return data?.settings;
 if(attribute==='frames')return data?.frames??[];
 if(attribute==='currentFrame')return data?.frames[replayStore.frame];
 if(attribute==='ending')return data?.ending;
 return (replayStore as any)[attribute];
}
