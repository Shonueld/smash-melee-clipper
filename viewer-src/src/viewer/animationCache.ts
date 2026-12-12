import { unzipSync, strFromU8 } from "fflate";
const zipsBaseUrl=()=>(globalThis as any).__MC_ZIPS__??"clipasset://viewer/";

export type AnimationFrames = string[];
export interface CharacterAnimations {
  [animationName: string]: AnimationFrames;
}

const animationsCache = new Map<number, CharacterAnimations>();
const pending=new Map<number,Promise<CharacterAnimations>>();

export const fetchAnimations = async (
  externalCharacterId: number
): Promise<CharacterAnimations> => {
  if (animationsCache.has(externalCharacterId)) {
    return animationsCache.get(externalCharacterId) as CharacterAnimations;
  }

  if(pending.has(externalCharacterId))return pending.get(externalCharacterId)!;
  let zipUrl = zipsBaseUrl();
  if (!zipUrl.endsWith("/")) zipUrl += "/";
  zipUrl += characterZipUrlByExternalId[externalCharacterId];

  const request=load(zipUrl);pending.set(externalCharacterId,request);
  let animations:CharacterAnimations;try{animations=await request;}finally{pending.delete(externalCharacterId);}
  animationsCache.set(externalCharacterId, animations);
  return animations;
};

const characterZipUrlByExternalId = [
  "zips/captainFalcon.zip",
  "zips/donkeyKong.zip",
  "zips/fox.zip",
  "zips/mrGameAndWatch.zip",
  "zips/kirby.zip",
  "zips/bowser.zip",
  "zips/link.zip",
  "zips/luigi.zip",
  "zips/mario.zip",
  "zips/marth.zip",
  "zips/mewtwo.zip",
  "zips/ness.zip",
  "zips/peach.zip",
  "zips/pikachu.zip",
  "zips/iceClimbers.zip",
  "zips/jigglypuff.zip",
  "zips/samus.zip",
  "zips/yoshi.zip",
  "zips/zelda.zip",
  "zips/sheik.zip",
  "zips/falco.zip",
  "zips/youngLink.zip",
  "zips/doctorMario.zip",
  "zips/roy.zip",
  "zips/pichu.zip",
  "zips/ganondorf.zip",
];

async function load(url: string): Promise<CharacterAnimations> {
  const response = await fetch(url);
  if(!response.ok)throw new Error("Character preview assets could not be loaded.");
  const animationsZip = await response.blob();
  const fileBuffers = unzipSync(
    new Uint8Array(await animationsZip.arrayBuffer())
  );
  return Object.fromEntries(
    Object.entries(fileBuffers).map(([name, buffer]) => [
      name.replace(".json", ""),
      JSON.parse(strFromU8(buffer)),
    ])
  );
}

/** Drops the cached character animations (they are fetched again when needed). */
export function clearAnimations(): void {
  animationsCache.clear();
}
