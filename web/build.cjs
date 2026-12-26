// Bundle all local assets before compiling the native program.
const fs=require('node:fs');
const {Resvg}=require('@resvg/resvg-js');
const esbuild=require('esbuild');
const read=f=>fs.readFileSync('web/'+f,'utf8');
fs.mkdirSync('dist',{recursive:true});
const logo=read('logo.svg');
const html=read('index.html').replace('<!-- WELCOME -->',()=>read('welcome.html')).replace('<!-- EMBLEM -->',()=>logo);
fs.writeFileSync('dist/index.html',html);
fs.writeFileSync('dist/studio.css',read('studio.css')+'\n'+read('camera.css'));
esbuild.buildSync({entryPoints:['web/app.js'],platform:'browser',format:'iife',target:'es2020',
  bundle:true,minify:true,legalComments:'inline',charset:'utf8',outfile:'dist/studio.js',
  banner:{js:'/*!\n'+fs.readFileSync('node_modules/three/LICENSE','utf8')+'*/'}});
const icon=new Resvg(logo).render();
fs.writeFileSync('dist/icon.rgba',icon.pixels);
// Plain Win32 .res file: null header, one PNG icon, one icon group.
function record(type,id,body){
  const header=Buffer.alloc(32);
  header.writeUInt32LE(body.length);
  header.writeUInt32LE(header.length,4);
  header.writeUInt32LE(0xffff+type*65536,8);
  header.writeUInt32LE(0xffff+id*65536,12);
  if(id)header.writeUInt16LE(0x1030,20);
  return Buffer.concat([header,body,Buffer.alloc((4-body.length%4)%4)]);
}
const png=new Resvg(logo,{fitTo:{mode:'width',value:256}}).render().asPng();
const group=Buffer.alloc(20);
group.writeUInt16LE(1,2);
group.writeUInt16LE(1,4);
group.writeUInt16LE(1,10);
group.writeUInt16LE(32,12);
group.writeUInt32LE(png.length,14);
group.writeUInt16LE(1,18);
fs.writeFileSync('dist/nya.res',Buffer.concat([record(0,0,Buffer.alloc(0)),record(3,1,png),record(14,1,group)]));

// Use the same vector artwork in the native Rune views. Fixed-size RGBA
// resources keep the shipping application independent of an SVG decoder.
const mascot=read('welcome.html').match(/<svg viewBox="0 0 430 245"[\s\S]*?<\/svg>/)[0]
  .replace('<svg ','<svg xmlns="http://www.w3.org/2000/svg" width="860" height="490" ');
const rendered = new Resvg(mascot).render();
if(rendered.width!==860||rendered.height!==490)throw Error('Mascot dimensions');
fs.writeFileSync('dist/mascot.rgba',rendered.pixels);
