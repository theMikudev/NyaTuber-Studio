import {prepareLoop} from './loop.js';
import * as T from 'three';
import eyeMotion from './eye-motion.json';
import eyeDirections from './eye-directions.json';

export const bodyFields = [
  ['yaw','Kopf drehen',-13,13,'°'],
  ['ears','Ohren neigen',-100,100],
  ['hair','Zöpfe schwingen',-100,100],
  ['curl','Finger beugen',0,100],
  ['tail','Schweif heben',-100,100]
];
export const faceFields = [
  ['look','Blickrichtung',-100,100],
  ['Blink.L','Linkes Auge schließen',0,100],
  ['Blink.R','Rechtes Auge schließen',0,100],
  ['brows','Augenbrauen',-100,100],
  ['smile','Mundwinkel',-100,100],
  ['vowel','Mund öffnen',0,100]
];
export const sounds = {AA:'A', IH:'I', OU:'U', EE:'E', OH:'O'};
export const moods = {
  plain:{},
  smile:{smile:95,relax:60},
  wink:{'Blink.L':100,smile:100,relax:70},
  joy:{'Blink.L':100,'Blink.R':100,vowel:84,smile:42},
  wow:{vowel:74,sound:'OH',brows:80}
};
export const poses = {
  rest:{mood:'plain'},
  wave:{mood:'wink',yaw:4,ears:22,hair:-24,tail:22},
  stage:{mood:'smile',yaw:4,ears:-35,hair:26,tail:48,curl:7}
};
export function getPreset(key,fields,table,extra={}) {
  const values=Object.fromEntries(fields.map(([name])=>[name,0]));
  return Object.assign(values,extra,table[key]);
}

const R=Math.PI/180;
const tiltEuler=new T.Euler(0,0,0,'ZYX'),tiltRotation=new T.Quaternion();
function tilt(joint,x,y,z) {
  if(!(x||y||z)) return;
  joint.quaternion.multiply(tiltRotation.setFromEuler(tiltEuler.set(x*R,y*R,z*R)));
}
function aim(joint,x,y,z,roll=0) {
  const axis=new T.Vector3(x,y,z).normalize();
  const world=joint.getWorldQuaternion(new T.Quaternion());
  const current=new T.Vector3(0,1,0).applyQuaternion(world);
  const target=new T.Quaternion().setFromUnitVectors(current,axis).multiply(world);
  if(roll)target.premultiply(new T.Quaternion().setFromAxisAngle(axis,roll*R));
  joint.quaternion.copy(joint.parent.getWorldQuaternion(new T.Quaternion()).invert().multiply(target));
}

export function applyPose(model,{pose,body,face,axes,lids,mouth,motion}) {
  const b=name=>model.byName.get(name);
  for(const bone of model.bones) bone.quaternion.copy(bone.userData.rest);
  model.jump??=prepareLoop(b);
  model.jump.reset();
  tilt(b('head'),0,body.yaw,pose==='wave'?-2.8:0);
  if(pose==='wave') {
    // All vectors are expressed in the model's Y-up coordinate system.
    tilt(b('upper_arm.R'),-20.01,33.75,35.04);
    tilt(b('forearm.R'),-101.53,20.7,-36.92);
    tilt(b('hand.R'),-30.91,31.06,-27.92);
    aim(b('upper_arm.L'),.075,-.20,.008);
  }
  if(pose==='stage') {
    for(const s of [-1,1]){
      const tag=s===1?'.L':'.R';
      aim(b('upper_arm'+tag),s*.17,-.111,.048);
      aim(b('forearm'+tag),s*.23,.064,.125,-s*18);
      aim(b('hand'+tag),s*.84,.48,.12);
    }
  }
  for(const s of [-1,1]){
    const tag=s===1?'.L':'.R';
    tilt(b('eye'+tag),0,0,face.look*.075);
    tilt(b('ear'+tag),body.ears*.067,0,s*body.ears*.103);
    tilt(b('ear.tip'+tag),body.ears*.086,0,s*body.ears*.13);
    for(const digit of ['thumb','index','middle','ring','pinky']) {
      const weights=digit==='thumb'?[.29,.49,.59]:[.86,1,.72];
      weights.forEach((value,i)=>tilt(b(digit+'.0'+(i+1)+tag),body.curl*.39*value,0,0));
    }
    const sway=[.088,.127,.137,.157,.18,.21,.23,.27];
    sway.forEach((w,i)=>tilt(b('twin.0'+(i+1)+tag),Math.abs(body.hair)*.032*w,0,body.hair*.137*w));
  }
  for(const [i,w] of [2,3.8,4,3.5,2,.75].entries())
    tilt(b('plume.'+String(i+4).padStart(2,'0')),w*body.tail*.01,0,0);
  const step=motion?.step;
  if(step)model.jump.apply(step,tilt);
  // Let the bell follow a deeply flexed wrist, keeping the fingertips clear
  // of the rear lining. Both sleeves use the same local X convention.
  for(const side of ['.L','.R']){
    const wrist=axes.get('hand'+side)?.[0]??0,cuff=b('cuff'+side);
    if(cuff&&wrist>22)tilt(cuff,Math.min(9.2,.4*(wrist-22)),0,0);
  }
  for(const [name,xyz] of axes) tilt(b(name),...xyz);
  if(motion)for(const [name,xyz] of motion.offsets)tilt(b(name),...xyz);
  model.blend({
    ...lids.weights,
    ...mouth.weights,
    ...motion?.weights,
    BrowUp:Math.max(face.brows/100,0), BrowAngry:Math.max(-face.brows/100,0), BrowRelax:face.relax/100,
    Bell:Math.max(pose==='stage'?.8:0,step?.flare||0)
  });
}

// glTF joints encode the local pose but omit the length of unattached tips.
// Use AOI's source lengths in metres for those drawing handles only.
const tips={
  root:.1344, head:.1949, eye:.0381, toe:.0741,'ribbon.ankle.a':.0664,'ribbon.ankle.b':.0765,
  'ribbon.garter.02':.1683,hand:.0611,'index.03':.0159,'middle.03':.0167,'ring.03':.0201,
  'pinky.03':.0152,'thumb.03':.0196,cuff:.2479, 'sleeve_ribbon.02':.0556,'tie.04':.0889,
  waist_ribbon:.0698,'twin.08':.1305,'fringe.02':.1084,'ear.tip':.0653,'plume.13':.0654,
  'plume.ribbon':.0571
};
export function lengthOf(bone) {
  const next=bone.children.find(c=>Math.hypot(c.position.x,c.position.z)<.0001 && c.position.y>0);
  const key=bone.name.replace(/\.[LR]$/,'');
  if(next) return next.position.y;
  if(key.startsWith('pleat.'))return [.1345,.1325,.1279,.124,.1225,.124,.1279,.1325][(Number(key.slice(6))-1)%8];
  return tips[key]||.065;
}

export const groups=[
  ['Körper',/^(root|hips|spine|chest|neck|head)$/],
  ['Augen und Ohren',/^(ear|eye)/],
  ['Arme',/^(clavicle|upper_arm|forearm|hand)/],
  ['Beine',/^(thigh|shin|foot|toe)/],
  ['Finger links',/^(thumb|index|middle|ring|pinky).*L$/],
  ['Finger rechts',/^(thumb|index|middle|ring|pinky).*R$/],
  ['Haare',/^(twin|fringe)/],
  ['Schweif',/^plume/],
  ['Rock',/^pleat/],
  ['Accessoires',/.*/]
];

export class Guides {
  constructor(canvas,model) {
    this.ctx=canvas.getContext('2d',{willReadFrequently:true});
    this.handles=model.bones.map((bone,index)=>({bone,index,length:lengthOf(bone)}));
    this.enabled=false;
  }
  render(camera,width,height,selected) {
    if(selected===null&&!this.enabled)return;
    const ctx=this.ctx;
    ctx.setTransform(ctx.canvas.width/width,0,0,ctx.canvas.height/height,0,0);
    ctx.clearRect(0,0,width,height);
    this.enabled=selected!==null;
    if(!this.enabled)return;
    const project=p=>{p.project(camera);return [(p.x+1)*width/2,(1-p.y)*height/2,p.z]};
    const point=new T.Vector3();
    for(const h of this.handles) {
      [h.x,h.y,h.depth]=project(point.setFromMatrixPosition(h.bone.matrixWorld));
      [h.u,h.v]=project(point.set(0,h.length,0).applyMatrix4(h.bone.matrixWorld));
      h.hot=h.bone.name===selected;
    }
    this.handles.sort((a,b)=>a.hot-b.hot||b.depth-a.depth);
    ctx.lineJoin='round';
    ctx.lineCap='round';
    for(const h of this.handles) {
      const top=h.hot;
      const small=h.length<.05 || /^(pleat|tie|cuff|sleeve|ribbon|waist)/.test(h.bone.name);
      const color=top?'#f3287b':small?'#3461a8':'#028793';
      const factor=top?1.5:small?.63:1;
      ctx.globalAlpha=top?1:small?.77:.95;
      ctx.beginPath();ctx.moveTo(h.x,h.y);ctx.lineTo(h.u,h.v);
      ctx.lineWidth=4.2*factor;ctx.strokeStyle='#fcfeff';ctx.stroke();
      ctx.lineWidth=2.3*factor;ctx.strokeStyle=color;ctx.stroke();
      for(const [x,y] of [[h.x,h.y],[h.u,h.v]]) {
        ctx.beginPath();ctx.arc(x,y,3.2*factor,0,2*Math.PI);
        ctx.fillStyle=top?color:'#fff';ctx.fill();
        ctx.lineWidth=1.5*factor;ctx.strokeStyle=top?'#fff':color;ctx.stroke();
      }
    }
  }
  closest(x,y,tolerance=9) {
    if(!this.enabled)return;
    let best;
    for(const h of this.handles) {
      const dx=h.u-h.x,dy=h.v-h.y;
      const t=T.MathUtils.clamp(((x-h.x)*dx+(y-h.y)*dy)/(dx*dx+dy*dy||1),0,1);
      const d=Math.hypot(h.x+t*dx-x,h.y+t*dy-y);
      if(d<=tolerance){tolerance=d;best=h.bone.name}
    }
    return best;
  }
}

// The lid uses a single bounded, monotone channel. Each individual layer of
// the iris uses its own pair of positive morphs and the timing data shared
// with Blender. The two sides have slightly different phases and periods.
const smooth=f=>f<=0?0:f>=1?1:f*f*(3-2*f);
const bump=(age,start,peak,finish)=>age<peak?smooth((age-start)/(peak-start)):1-smooth((age-peak)/(finish-peak));
const closeTime=110,holdTime=60,openTime=155;
const release=closeTime+holdTime;
// The contact and rebound follow the same wavefront. Switching its
// direction changes only phase and polarity, preserving individual gains.
function channels(side,mode) {
  return eyeMotion.map(item=>({
    down:item.down+'.'+side,up:item.up+'.'+side,
    lag:mode.lag[item.part+'.'+side],sign:mode.sign,
    period:side==='R'?item.periodR:item.period,
    damping:item.damping,gain:item.gain
  }));
}
function displacement(channel,seconds,hit,ring) {
  const {lag,period,damping,gain}=channel;
  const t=seconds-(.270+lag/1000);
  const amplitude=Math.min(1,Math.max(0,16*t+1),Math.max(0,12*(1-seconds)));
  const wave=ring*gain*Math.cos(2*Math.PI*1000*t/period)*amplitude*Math.exp(-damping*Math.max(0,t-.100));
  const contact=hit*gain*.72*Math.max(0,1-Math.abs(seconds*20-(1+lag*.020)));
  return channel.sign*(Math.max(0,wave,contact)-Math.max(0,-wave));
}
function phase(p,endHit) {
  const {from,to,age,strength}=p;
  if(p.preview)return {blink:0,seconds:age/1000,hit:1,ring:1,done:age>=1000};
  if(p.once&&!p.shut) {
    // The full one-second response. Only the first 325 ms move the lid.
    const blink=age<release?from+(1-from)*smooth(age/closeTime):1-(1-to)*smooth((age-release)/openTime);
    return {blink,seconds:age/1000,hit:strength,ring:Math.sqrt(1-to),done:age>=1000};
  }
  if(p.once) {
    // A blink invoked on a fully closed expression briefly opens both eyes,
    // lets the first two oscillations show, then restores that expression.
    const blink=age<500?from*(1-smooth(age/openTime)):smooth((age-500)/closeTime);
    return {blink,seconds:(age+release)/1000,hit:0,ring:strength,done:age>=830};
  }
  const span=Math.abs(to-from);
  const base=p.opening?openTime:closeTime;
  const duration=p.manual?Math.max(28,base*Math.sqrt(span)):base;
  const u=Math.min(1,age/duration);
  const progress=p.manual&&span<.25?1-(1-u)**3:smooth(u);
  const blink=u===1?to:from+(to-from)*progress;
  // Scale only the travel time of a short slider drag. Once the lid comes
  // to rest each spring continues with its own physical period and damping.
  const elapsed=age<duration?base*u:base+age-duration;
  if(p.opening)return {blink,seconds:(elapsed+release)/1000,hit:0,ring:strength,done:elapsed+release>=1000};
  return {blink,seconds:elapsed/1000,hit:strength,ring:0,done:elapsed>=endHit};
}

export class Eyelids {
  constructor() {
    this.eyes=['L','R'].map(side=>({side}));
    this.reset();
  }
  setDirection(id) {
    const mode=eyeDirections.find(item=>item.id===id);
    if(!mode)throw Error('Unbekannte Wellenrichtung '+id);
    this.direction=id;
    this.endHit=100+Math.max(...Object.values(mode.lag));
    for(const eye of this.eyes)eye.channels=channels(eye.side,mode);
  }
  reset() {
    this.setDirection('down');
    this.slow=false;
    this.isIdle=false;
    this.weights={};
    for(const eye of this.eyes){
      eye.blink=0;
      eye.offsets=new Float64Array(eye.channels.length);
      eye.strengths=new Float64Array(eye.channels.length).fill(.97);
      eye.play=null;
      this.write(eye);
    }
  }
  write(eye) {
    this.weights['Blink.'+eye.side]=eye.blink;
    for(const [i,channel] of eye.channels.entries()){
      const x=eye.offsets[i]*eye.strengths[i];
      this.weights[channel.down]=Math.max(0,x);
      this.weights[channel.up]=Math.max(0,-x);
    }
  }
  get active() {return this.eyes.some(eye=>eye.play)}
  get solo() {return this.eyes.some(eye=>eye.play?.solo!=null)}
  get wave() {return this.eyes.some(eye=>eye.play?.preview&&eye.play.solo==null)}
  idle(age) {
    if(this.active||(!this.isIdle&&age==null))return false;
    this.isIdle=age!=null;
    const state=this.isIdle?phase({once:true,from:0,to:0,strength:1,age}):null;
    for(const eye of this.eyes) {
      eye.blink=state?.blink||0;
      for(const [i,channel] of eye.channels.entries())
        eye.offsets[i]=state?displacement(channel,state.seconds,1,1):0;
      this.write(eye);
    }
    return true;
  }
  strength(side,index,value) {
    const eye=this.eyes.find(e=>e.side===side);
    if(value!=null){
      eye.strengths[index]=Math.min(1,Math.max(0,value));
      this.write(eye);
    }
    return eye.strengths[index];
  }
  stopPulse(){
    for(const eye of this.eyes)if(eye.play?.preview){
      eye.play=null;eye.offsets.fill(0);this.write(eye);
    }
  }
  fullWave(now=performance.now()) {this.pulse(null,null,now)}
  pulse(side,index,now=performance.now()) {
    this.isIdle=false;
    for(const eye of this.eyes){
      eye.blink=0;eye.offsets.fill(0);eye.play=null;
      if(side==null||eye.side===side)eye.play={preview:true,solo:index,to:0,offsets:eye.offsets.slice(),age:0,mark:now};
      this.write(eye);
    }
  }
  to(face,{key,once=false,now=performance.now()}={}) {
    this.idle(null);
    this.stopPulse();
    const shut=face['Blink.L']===100&&face['Blink.R']===100;
    for(const eye of this.eyes) {
      const field='Blink.'+eye.side;
      if(key&&key!==field)continue;
      const to=face[field]/100,prior=eye.play;
      if(!once&&!prior&&eye.blink===to)continue;
      if(!once&&prior&&!prior.once&&prior.to===to)continue;
      const first=once?(shut?0:1):to,manual=!!key;
      // Preserve the full drag distance even when the slider generates
      // dozens of input events before the user releases the pointer.
      const opening=first<eye.blink;
      const origin=manual&&prior?.manual&&prior.opening===opening?prior.origin:eye.blink;
      const strength=Math.sqrt(Math.abs(first-origin));
      eye.play={from:eye.blink,offsets:eye.offsets.slice(),to,once,shut,manual,mark:now,age:0,opening,origin,strength};
    }
  }
  advance(now,maxStep=Infinity) {
    for(const eye of this.eyes) {
      const p=eye.play;
      if(!p)continue;
      const speed=this.slow&&(p.preview||p.once) ? .5 : 1;
      p.age+=speed*Math.min(maxStep,Math.max(0,now-p.mark));
      p.mark=Math.max(now,p.mark);
      const state=phase(p,this.endHit);
      if(state.done) {
        eye.blink=p.to;eye.offsets.fill(0);eye.play=null;
      }else{
        eye.blink=state.blink;
        const residual=1-smooth(p.age/54);
        for(const [i,channel] of eye.channels.entries()){
          if(p.solo!=null&&i!==p.solo)continue;
          const wave=displacement(channel,state.seconds,state.hit,state.ring);
          eye.offsets[i]=Math.max(-1,Math.min(1,wave+residual*p.offsets[i]));
        }
      }
      this.write(eye);
    }
  }
}

// Speech keys are independent from blinking. A new vowel starts at the
// currently visible blend and crossfades smoothly to its new shape.
const mouthFields=['Smile','Frown',...Object.keys(sounds)];
const restingMouth=()=>({Smile:0,Frown:0,AA:0,IH:0,OU:0,EE:0,OH:0,LipPress:0,LipSoft:0});
function lipContact(t) {
  if(t<=0||t>=268)return 0;
  if(t<=42)return .6*smooth(t/42);
  if(t<=103)return .6-.55*smooth((t-42)/61);
  if(t<=158)return .05+.13*smooth((t-103)/55);
  return .18*(1-smooth((t-158)/110));
}
export class Mouth {
  constructor(){this.reset()}
  reset(){
    this.weights=restingMouth();
    this.target=restingMouth();
    this.play=null;
    this.opened=false;
  }
  get active(){return !!this.play}
  to(face,{manual=false,release=false,now=performance.now()}={}) {
    const target=restingMouth();
    target[face.sound]=face.vowel/100;
    target.Smile=Math.max(0,face.smile/100);
    target.Frown=Math.max(0,-face.smile/100);
    const changed=mouthFields.some(k=>this.target[k]!==target[k]);
    if(this.play?.contact&&release&&!changed)return;
    const contact=face.vowel===0&&(this.opened||release);
    if(!changed&&!contact)return;
    if(face.vowel>4)this.opened=true;
    if(contact)this.opened=false;
    const span=Math.max(...mouthFields.map(k=>Math.abs(this.weights[k]-target[k])));
    const duration=manual?26+72*Math.sqrt(span):144;
    this.target=target;
    this.play={from:{...this.weights},target,duration,contact,manual,mark:now,age:0};
  }
  advance(now) {
    const p=this.play;
    if(!p)return;
    p.age+=Math.min(56,Math.max(0,now-p.mark));
    p.mark=now;
    const u=Math.min(1,p.age/p.duration);
    const blend=p.manual?1-(1-u)**3:smooth(u);
    for(const key of mouthFields)this.weights[key]=p.from[key]+(p.target[key]-p.from[key])*blend;
    const t=p.age-p.duration;
    this.weights.LipPress=p.from.LipPress*(1-blend)+(p.contact?lipContact(t):0);
    this.weights.LipSoft=p.from.LipSoft*(1-blend)+(p.contact?.35*bump(t,46,105,202):0);
    if(t>=(p.contact?268:0)){
      this.weights={...p.target};this.play=null;
    }
  }
}
