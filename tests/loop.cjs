/** node tests/loop.cjs [AOI.glb | AOI.nyatube]
 * Exercise the production pose, IK and spring code without a GPU or a browser.
 * With a model, check the skinned soles as well as the foot and toe joints. */
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const T=require('three');
const {buildSync}=require('esbuild');

const script=buildSync({
  stdin:{resolveDir:path.resolve(__dirname,'../web'),contents:
    "export * from './motion.js'; export * from './rig.js'; export * from './model.js';"},
  bundle:true,platform:'node',external:['three'],format:'cjs',write:false
}).outputFiles[0].text;
const api={};
new Function('module','require',script)(api,require);
const {CatMotion,motionBones,loadAOI,applyPose,bodyFields,faceFields,getPreset,poses,moods}=api.exports;

const scene=new T.Scene(),sides=['L','R'];
function fixture(){
  const byName=new Map();
  function add(name,parent,x=0,y=0,z=0){
    const b=new T.Bone();
    b.name=name;b.position.set(x,y,z);b.userData.rest=b.quaternion.clone();
    (byName.get(parent)||scene).add(b);
    byName.set(name,b);
  }
  add('root');add('hips','root',0,.95);
  for(const name of motionBones)add(name,'hips');
  for(const side of sides){
    const s=side==='L'?1:-1;
    add('upper_arm.'+side,'chest');
    add('hand.'+side,'upper_arm.'+side);
    add('cuff.'+side,'upper_arm.'+side);
    add('thigh.'+side,'hips',s*.08,0,0);
    add('shin.'+side,'thigh.'+side,.011,-.39,.02);
    add('foot.'+side,'shin.'+side,s*.035,-.4,-.038);
    add('toe.'+side,'foot.'+side,0,-.115,.11);
  }
  return {byName,bones:[...byName.values()],blend(){}};
}
function load(file){
  const bytes=fs.readFileSync(file);
  const offset=bytes.toString('ascii',0,8)==='NYATUBE\0'?28+bytes.readUInt32LE(12):0;
  return loadAOI(scene,new Uint8Array(bytes.subarray(offset)));
}
const model=process.argv[2]?load(process.argv[2]):fixture();
const motion=new CatMotion();
const state={pose:'rest',body:getPreset('rest',bodyFields,poses),
  face:getPreset('plain',faceFields,moods,{relax:0}),axes:new Map(),lids:{},mouth:{},motion};
function draw(ms){
  motion.advance(ms);
  applyPose(model,state);
  scene.updateMatrixWorld(true);
}
const bone=name=>model.byName.get(name);
const pos=name=>bone(name).getWorldPosition(new T.Vector3());
const snapshot=()=>[...model.bones.flatMap(b=>b.matrixWorld.elements),...Object.values(motion.weights)];
const delta=(a,b)=>Math.max(...a.map((v,i)=>Math.abs(v-b[i])));
draw(0);
const rest=snapshot(),origin=pos('root'),rotation=bone('root').quaternion.clone();
const feet=sides.flatMap(s=>['foot.'+s,'toe.'+s]).map(name=>({name,rest:pos(name)}));

// Only sample the bottom centimetre of vertices used in the moving preview.
const soles=[new Set(),new Set()],point=new T.Vector3(),mesh=model.figure;
if(mesh){
  model.detail(true);
  const {position}=mesh.geometry.attributes;
  for(const i of mesh.geometry.index.array)if(position.getY(i)<.01)
    soles[Number(position.getX(i)<0)].add(i);
  assert(soles.every(s=>s.size>0),'Missing sole vertices');
}
function floor(ids){
  let y=Infinity;
  for(const i of ids)y=Math.min(y,mesh.getVertexPosition(i,point).applyMatrix4(mesh.matrixWorld).y);
  return y;
}
const ground=mesh?soles.map(floor):[];
const up=new T.Vector3(0,1,0);
let drift=0,penetration=0,apex=0;
motion.toggleLoop();
for(let beat=0;beat<4;beat++){
  const times=new Set(Array.from({length:150},(_,i)=>10*i));
  for(const t of [316,429,431,588,745,746,747,859])times.add(t);
  for(const t of [...times].sort((a,b)=>a-b)){
    const ms=beat*1500+t;
    draw(ms);
    const step=motion.step,air=t>430&&t<746;
    const yaw=(beat+Number(t>=746))*Math.PI/2;
    if(!air)assert(Math.abs(step.angle-yaw)<1e-8,'Turn on the ground at '+ms);
    else assert(step.angle>yaw&&step.angle<yaw+Math.PI/2,'Wrong turn at '+ms);
    const spin=new T.Quaternion().setFromAxisAngle(up,step.angle);
    assert(bone('root').quaternion.angleTo(spin.clone().multiply(rotation))<1e-6);
    const lift=air?step.height+step.tuck:0;
    for(const foot of feet){
      const expected=foot.rest.clone().sub(origin).applyQuaternion(spin).add(origin);
      expected.y+=lift;
      drift=Math.max(drift,expected.distanceTo(pos(foot.name)));
      assert(drift<1e-5,foot.name+' slipped at '+ms+' ms');
    }
    for(const [i,y] of ground.entries()){
      const height=floor(soles[i])-y;
      penetration=Math.max(penetration,-height);
      assert(Math.abs(height-lift)<1e-5,'Boot lost contact or clipped at '+ms+' ms');
    }
    const dy=pos('root').y-origin.y;
    if(t===316||t===859)assert(dy<-.035,'No leg compression');
    if(t===588){
      assert(Math.abs(step.angle-yaw-Math.PI/4)<1e-6,'Turn missed the apex');
      assert(dy>.12&&dy<.125&&lift>.14,'Wrong jump height');
      apex=dy;
    }
  }
}
// Compare world transforms across the 360° wrap, then a complete 12 s
// secondary-motion cycle later, once the recurring impulses have warmed up.
draw(5999.999);
const before=snapshot();
draw(6000);
const seam=snapshot();
assert(delta(before,seam)<1e-4,'Pose discontinuity at the turn seam');
draw(18000);
assert(delta(seam,snapshot())<1e-6,'Repeated turns drift over time');

draw(18588);
motion.modeTo('pause');
const paused=snapshot();
draw(23000);
assert.deepEqual(snapshot(),paused);
motion.modeTo('on');
draw(26000);
assert.deepEqual(snapshot(),paused,'Pausing accrued time');
motion.reset();
draw(26100);
assert(!motion.loop&&!motion.step);
assert.deepEqual(snapshot(),rest,'Reset left a pose or spring impulse behind');

// The cuff follows deep wrist flexion, without accumulating or leaking to
// the opposite wrist. The joint is optional in the file format.
for(const side of sides){
  const cuff=bone('cuff.'+side);
  if(!cuff)continue;
  for(const [wrist,correction] of [[15,0],[22,0],[30,3.2],[45,9.2],[0,0]]){
    state.axes.set('hand.'+side,[wrist,0,0]);
    draw(26100);
    const degrees=cuff.quaternion.angleTo(cuff.userData.rest)*180/Math.PI;
    assert(Math.abs(degrees-correction)<.0001,'Cuff angle '+degrees);
  }
  state.axes.clear();
}

// Subtract the ordinary idle movement to isolate the first preparation kick.
// Ear tips and the ends of the hair must lag behind their roots.
function at(ms,loop,increment){
  const m=new CatMotion();
  if(loop)m.toggleLoop();
  m.advance(0);
  if(increment)for(let t=increment;t<ms;t+=increment)m.advance(t);
  m.advance(ms);
  return m;
}
function reaction(ms,name){
  const values=m=>name?m.offsets.get(name):Object.values(m.weights);
  return delta(values(at(ms,true)),values(at(ms,false)));
}
for(const [name,early,late] of [
  ['ear.L',244,260],['ear.tip.L',260,282],['twin.08.L',405,428],
  ['plume.13',430,465],[null,260,305]
]){
  assert.equal(reaction(early,name),0,name+' reacted early');
  assert(reaction(late,name)>1e-5,name+' did not react');
}
// Stop one copy just before touchdown. Both copies keep the preparation
// and launch impulses, so the difference isolates the landing response.
const landing=at(745,true),control=at(745,true);
control.toggleLoop();
control.advance(745);
for(const [ms,ears,body] of [[746,false,false],[753,true,false],[804,true,true]]){
  landing.advance(ms);control.advance(ms);
  const ear=delta(landing.offsets.get('ear.L'),control.offsets.get('ear.L'));
  const soft=delta(Object.values(landing.weights),Object.values(control.weights));
  assert.equal(ear>1e-6,ears,'Ear timing at '+ms);
  assert.equal(soft>1e-6,body,'Body timing at '+ms);
}
const result=m=>Array.from(m.offsets.values()).flat().concat(Object.values(m.weights));
for(const ms of [747,826,1000,2630]){
  assert(delta(result(at(ms,true)),result(at(ms,true,9)))<1e-8,'Skipped impact at '+ms);
}
console.log('PASS',JSON.stringify({turns:4,apex,drift,penetration,soleSamples:soles.map(s=>s.size)}));
