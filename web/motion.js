import {sampleLoop,impacts} from './loop.js';
import sequence from './cat-motion.json';

// The bone table uses local rotations in degrees. The signed soft-body
// samples use positive and negative morph targets on the dressed mesh.
export const motionGroups={
  Schweif:'tail', Ohren:'ears', Haare:'hair', Krawatte:'tie',
  Haltung:'posture', Brust:'torso', Bauch:'belly', Oberschenkel:'thighs'
};
const names=Object.keys(motionGroups);
const clamp=(value,limit)=>Math.max(-limit,Math.min(limit,value));
const {fps,frames,rotations}=sequence;
const permitted={
  Schweif:/^plume\.(0[1-9]|1[0-3]|ribbon)$/,
  Haare:/^(twin\.0[1-8]|fringe\.0[12])\.[LR]$/,
  Ohren:/^ear(\.tip)?\.[LR]$/,
  Krawatte:/^tie\.0[1-4]$/,
  Haltung:/^(spine|chest|head)$/
};
const tissue=[
  ['Torso','Brust',.032,22.4,6.65],
  ['Belly','Bauch',.043,20.8,6.05],
  ['Thigh.L','Oberschenkel',.021,25.3,7.3],
  ['Thigh.R','Oberschenkel',.029,24.6,7.1]
];

// A small kick propagates down a chain at a finite speed. Subsequent links
// are softer and settle at a lower frequency than the root. A pair of
// different, damped angular modes handles lateral and forward impulses.
function profile(name) {
  if(permitted.Haltung.test(name))return {};
  const s=name.endsWith('.R')?-1:1;
  const [kind,link]=name.split('.');
  const i=Number(link)-1;
  if(kind==='ear'){
    const tip=link==='tip'?1:0;
    return {lag:.024*tip,omega:32-4*tip+s*.7,beta:8.7-tip,apply:(x,y,r)=>{
      r[0]+=(1.75+1.35*tip)*y+s*.52*x;
      r[2]+=(2.8+1.8*tip)*x+s*(1.1+tip)*y;
    }};
  }
  if(kind==='fringe')return {lag:.025*i,omega:21-3*i+s*.44,beta:6.1,apply:(x,y,r)=>{
    r[0]-=(.44+.23*i)*y;
    r[2]+=(.85+.44*i)*x;
  }};
  if(kind==='twin'){
    const f=i/7,scale=s===1?.79:1;
    return {lag:.024*i,omega:13.6-3.3*f+s*.34,beta:4.65-1.2*f,apply:(x,y,r)=>{
      r[0]+=scale*(.16+.42*f)*(.78*y+s*.23*x);
      r[1]+=scale*(.13+.48*f)*x;
      r[2]+=scale*(.28+1.05*f)*(x+s*.21*y);
    }};
  }
  if(kind==='tie')return {lag:.023*i,omega:16.5-i*.92,beta:4.9-i*.23,apply:(x,y,r)=>{
    // The local X lift is one-sided to clear the front of the bodice.
    r[0]-=(.16+.15*i)*Math.abs(y+.38*x);
    r[1]+=(.37+.36*i)*x;
    r[2]+=(1.7+.61*i)*(x+.31*y);
  }};
  if(link==='ribbon')return {lag:.19,omega:19.1,beta:5.25,apply:(x,y,r)=>{
    r[0]+=5.1*y;r[2]+=5.4*x;
  }};
  const f=i/12,middle=Math.sin(Math.PI*f);
  return {lag:.016*i,omega:12.1-3.7*f,beta:4.5-1.26*f,apply:(x,y,r)=>{
    r[0]+=(.14+middle*1.35)*(y+.24*x);
    r[2]+=(.11+f*f*1.68)*(x+.27*y);
  }};
}
function track(group,name){
  if(!permitted[group].test(name)||rotations[name]?.length!==frames+1)
    throw Error('Ungültige Bewegungsdaten für '+name);
  return {group,name,samples:rotations[name],...profile(name)};
}
const tracks=Object.keys(permitted).flatMap(group=>sequence.groups[group].map(name=>track(group,name)));
export const motionBones=new Set(tracks.map(track=>track.name));

function interpolate(a,b,c,d,t){
  const m=(c-a)*.5,n=(d-b)*.5;
  return b+t*(m+t*(3*(c-b)-2*m-n+t*(2*(b-c)+m+n)));
}
function sample(table,frame,result){
  // Periodic cubic Hermite interpolation keeps velocity continuous at the
  // seam, as well as at every 48 Hz sample of the baked spring solution.
  const k=Math.floor(frame),t=frame-k;
  const a=table[(k+frames-1)%frames],b=table[k],c=table[(k+1)%frames],d=table[(k+2)%frames];
  if(!result)return interpolate(a,b,c,d,t);
  for(let j=0;j<3;j++)result[j]=interpolate(a[j],b[j],c[j],d[j],t);
}

export class CatMotion {
  constructor(){
    this.offsets=new Map(tracks.map(({name})=>[name,[0,0,0]]));
    this.weights={};
    this.reset();
  }
  reset(){
    this.mode='on';
    this.levels=Object.fromEntries(names.map(k=>[k,1]));
    this.rewind();
  }
  rewind(){
    this.loop=false;
    this.loopTime=0;
    this.step=null;
    this.clock=0;
    this.last=null;
    this.kicks=Object.fromEntries(names.map(k=>[k,[]]));
    this.evaluate();
  }
  get active(){return this.mode==='on'&&(this.loop||names.some(k=>this.levels[k]>0))}
  toggleLoop(){
    this.loop=!this.loop;
    if(this.loop)this.mode='on';
    this.last=null;
    this.loopTime=0;
    this.evaluate();
  }
  get blinkAge(){
    if(this.mode==='off'||!this.levels.Haltung)return null;
    const time=this.clock%(frames/fps);
    for(const start of sequence.blinks)if(time>=start&&time<start+1)return 1000*(time-start);
    return null;
  }
  modeTo(mode){
    this.mode=mode;this.last=null;
    if(mode==='off')this.rewind();
    else this.evaluate();
  }
  level(group,value){
    const active=this.active;
    this.levels[group]=Math.max(0,Math.min(1,value));
    if(active!==this.active)this.last=null;
    if(!this.levels[group])this.kicks[group]=[];
    this.evaluate();
  }
  kick(group,x,y,age=0){
    if(!this.active||!this.levels[group]||!(x||y))return;
    const pulses=this.kicks[group];
    // Integrate pointer events in one time bin, independent of input rate.
    let kick=pulses.at(-1);
    if(!kick||age||this.clock-kick.at>=1/120){
      kick={at:this.clock-age,x:0,y:0};
      pulses.push(kick);
    }
    kick.x=clamp(kick.x+x,2.4);
    kick.y=clamp(kick.y+y,2.4);
  }
  gesture(x,y,age=0){
    this.kick('Haare',x,.86*y,age);
    this.kick('Schweif',-.68*x,.76*y,age);
    this.kick('Ohren',-.81*x,.9*y,age);
    this.kick('Krawatte',.9*x,.85*y,age);
    this.transfer(x*.45,y*.38,age);
  }
  transfer(x,y,age=0){
    // A weight transfer has opposite support directions at the thighs.
    // The upper layers follow the common vertical acceleration only.
    this.kick('Brust',0,y+.15*x,age);
    this.kick('Bauch',0,y+.19*x,age);
    this.kick('Oberschenkel',x,y,age);
  }
  control(key,delta){
    if(key==='yaw')this.gesture(-delta*.084,delta*.018);
    if(key==='ears')this.kick('Ohren',0,-delta*.022);
    if(key==='hair')this.kick('Haare',-delta*.018,Math.abs(delta)*.003);
    if(key==='tail')this.kick('Schweif',delta*.009,-delta*.019);
  }
  joint(name,axis,delta){
    const x=axis===0?0:-.066*delta,y=axis===0?-.066*delta:0;
    if(/^(hips|root|head|neck|spine|chest)$/.test(name))this.gesture(x,y);
    else if(/^(thigh|shin|foot|upper_arm|clavicle)/.test(name))this.transfer(.26*x,.46*y);
    else for(const group of Object.keys(permitted))if(permitted[group].test(name))this.kick(group,x,y);
  }
  advance(now){
    if(!this.active){this.last=null;return}
    const dt=this.last==null?0:Math.max(0,(now-this.last)*.001);
    this.last=now;this.clock+=dt;
    if(this.loop){
      const before=this.loopTime;
      this.loopTime+=dt;
      impacts(before,this.loopTime,(x,y,age)=>this.gesture(x,y,age));
    }
    for(const pulses of Object.values(this.kicks)){
      while(pulses.length&&this.clock-pulses[0].at>2.65)pulses.shift();
    }
    this.evaluate();
  }
  evaluate(){
    this.step=this.loop?sampleLoop(this.loopTime):null;
    const frame=(this.clock*fps)%frames;
    for(const tr of tracks){
      const r=this.offsets.get(tr.name),gain=this.levels[tr.group];
      if(!gain||this.mode==='off'){r.fill(0);continue}
      sample(tr.samples,frame,r);
      let x=0,y=0;
      for(const pulse of this.kicks[tr.group]){
        const t=this.clock-pulse.at-tr.lag;
        if(t<=0)continue;
        // Exact solution of an underdamped oscillator with a velocity kick.
        // Taper the final subpixel tail so stale packets can be discarded.
        const env=Math.exp(-tr.beta*t)*Math.min(1,(2.65-this.clock+pulse.at)*5);
        x+=pulse.x*Math.sin(tr.omega*t)*env;
        y+=pulse.y*Math.sin(1.16*tr.omega*t)*env;
      }
      if(x||y)tr.apply(Math.tanh(x),Math.tanh(y),r);
      for(let j=0;j<3;j++)r[j]*=gain;
    }
    for(const [name,group,lag,omega,beta] of tissue){
      const [base,side]=name.split('.');
      const suffix=side?'.'+side:'';
      let response=0;
      for(const pulse of this.kicks[group]){
        const t=this.clock-pulse.at-lag;
        if(t<=0)continue;
        const support=side?(side==='L'?1:-1)*pulse.x*.51:0;
        response+=(pulse.y+support)*Math.sin(omega*t)*Math.exp(-beta*t);
      }
      const v=sample(sequence.soft[name],frame)+.145*Math.tanh(response);
      const w=this.mode==='off'?0:clamp(v,1)*this.levels[group];
      this.weights[base+'Down'+suffix]=Math.max(0,w);
      this.weights[base+'Up'+suffix]=Math.max(0,-w);
    }
  }
}
