import {Vector3,Quaternion} from 'three';

// Four quarter-turns, timed so both boots are clear of the ground while
// turning. The rest of the 1.5 s beat leaves time to see the springs settle.
const beat=1.5,launch=.43,flight=.316,land=launch+flight;
const smooth=x=>x*x*(3-2*x);
const ramp=(t,a,b)=>smooth(Math.min(1,Math.max(0,(t-a)/(b-a))));
const bump=(t,a,b,c)=>ramp(t,a,b)*(1-ramp(t,b,c));
const up=new Vector3(0,1,0), right=new Vector3(1,0,0);
const spin=new Quaternion();
export function sampleLoop(seconds){
  const cycle=seconds%(beat*4),t=cycle%beat;
  const u=Math.min(1,Math.max(0,(t-launch)/flight));
  const take=bump(t,.07,.316,launch),catching=bump(t,land,land+.113,1.19);
  const air=4*u*(1-u),turn=smooth(u);
  return {
    angle:(Math.floor(cycle/beat)+turn)*Math.PI/2,
    // Gravitational arc in metres, with separate leg compression at contact.
    height:.5*9.81*flight*flight*u*(1-u),
    crouch:.039*take+.048*catching,
    tuck:.023*air,arm:18*bump(t,.20,.56,1.12)+4*take+7*catching,
    lean:6*take+7*catching-2.6*air,
    twist:-8*take+11*air-5*catching,
    flare:.38*take+.74*bump(t,launch+.055,land,1.18)+.21*catching,
  };
}

// Deliver the impacts at their exact phase, even on a delayed animation frame.
export function impacts(before,after,send){
  for(let i=Math.floor(Math.max(before,after-2.65)/beat);i<=Math.floor(after/beat);i++){
    const hit=(phase,x,y)=>{
      const at=i*beat+phase;
      if(before<at&&at<=after)send(x,y,after-at);
    };
    hit(.245,-.52,-.72);
    hit(launch,-1.7,1.95);
    hit(land,1.82,2.38);
    hit(land+.137,-.56,-1.38);
  }
}

// Solve the two rigid links in the sagittal plane of each leg separately.
// This preserves the asymmetric stance, ankle orientation and sole contact.
function legParts(get,side){
  const a=get('thigh'+side),b=get('shin'+side),c=get('foot'+side);
  if(!a||!b||!c||b.parent!==a||c.parent!==b)return null;
  const pos=o=>o.getWorldPosition(new Vector3());
  const thigh=pos(b).sub(pos(a)),shin=pos(c).sub(pos(b)),line=thigh.clone().add(shin);
  const len=v=>Math.hypot(v.y,v.z);
  const alpha=v=>Math.atan2(v.z,-v.y);
  const axis=o=>right.clone().applyQuaternion(o.getWorldQuaternion(new Quaternion()).invert());
  return {a,b,c,x:axis(a),y:axis(b),z:axis(c),p:len(thigh),q:len(shin),h:-line.y,d:line.z,
    ta:alpha(thigh),sa:alpha(shin)};
}
function fold({a,b,c,x,y,z,p,q,h,d,ta,sa},amount){
  const r=Math.hypot(h-amount,d),f=Math.atan2(d,h-amount);
  if(r<1e-6||p<1e-6||q<1e-6)return;
  const elbow=(v,w)=>Math.acos(Math.max(-1,Math.min(1,(v*v+r*r-w*w)/(2*v*r))));
  const hip=ta-f-elbow(p,q),knee=sa-f+elbow(q,p);
  a.quaternion.multiply(spin.setFromAxisAngle(x,hip));
  b.quaternion.multiply(spin.setFromAxisAngle(y,knee-hip));
  c.quaternion.multiply(spin.setFromAxisAngle(z,-knee));
}
export function prepareLoop(get){
  const root=get('root'),origin=root.position.clone();
  const legs=['.L','.R'].map(s=>legParts(get,s)).filter(Boolean);
  return {reset(){root.position.copy(origin)},apply(step,tilt){
    const amount=step.crouch+step.tuck;
    for(const leg of legs)fold(leg,amount);
    tilt(get('spine'),step.lean,step.twist*.48,0);
    tilt(get('chest'),-step.lean*.32,step.twist*.3,0);
    tilt(get('head'),-step.lean*.47,step.twist*.22,0);
    for(const s of [-1,1]){
      const arm=get('upper_arm'+(s===1?'.L':'.R'));
      tilt(arm,-step.arm*.38,0,-s*step.arm);
    }
    root.position.y+=step.height-step.crouch;
    root.quaternion.premultiply(spin.setFromAxisAngle(up,step.angle));
  }};
}
