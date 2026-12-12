import {build} from 'esbuild';
import {solidPlugin} from 'esbuild-plugin-solid';
import fs from 'node:fs/promises';
const out='../public/vendor/slippi-viewer';
await fs.mkdir(out,{recursive:true});
await build({entryPoints:['src/clip-parser.ts'],outfile:out+'/parser.js',bundle:true,minify:true,external:['util'],logLevel:'info'});
await build({entryPoints:['src/clip-viewer.tsx'],outfile:out+'/viewer.js',bundle:true,minify:true,plugins:[solidPlugin()],external:['util'],logLevel:'info'});

const {execFileSync}=await import('node:child_process');
execFileSync(process.execPath,['node_modules/tailwindcss/lib/cli.js','-c','tailwind.config.js','-i','src/css/index.css','-o',out+'/viewer.css','--minify'],{stdio:'inherit'});
await fs.appendFile(out+'/viewer.css',':host{display:block;width:100%;height:100%;background:#f8fafc;color:#18202d}.clip-svg{display:block;width:100%;height:100%;background:#f8fafc}');
