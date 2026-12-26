import * as T from 'three';
const clamp=T.MathUtils.clamp;
const fixed={front:0,side:Math.PI*.5,back:Math.PI,portrait:0};

export class Navigation {
  constructor(canvas,guides,invalidate,choose,spinChange,impulse) {
    this.canvas=canvas;
    this.guides=guides;
    this.invalidate=invalidate;
    this.choose=choose;
    this.spinChange=spinChange;
    this.impulse=impulse;
    this.camera=new T.OrthographicCamera(-1,1,1,-1,.1,10);
    this.center=new T.Vector3();
    this.right=new T.Vector3();
    this.up=new T.Vector3();
    this.pointers=new Map();
    this.spin=false;
    this.resize();
    this.preset('front');
    this.listeners();
  }
  resize() {
    this.w=Math.max(1,this.canvas.clientWidth);
    this.h=Math.max(1,this.canvas.clientHeight);
    const rail=parseFloat(getComputedStyle(this.canvas).getPropertyValue('--rail'))||0;
    this.visible=Math.max(1,this.h-rail);
    const aspect=this.w/this.visible;
    this.base=Math.max(1.908,1.34/aspect);
    this.portraitZoom=this.base/Math.max(.482,.54/aspect);
    if(this.view==='portrait')this.zoom=this.portraitZoom;
  }
  preset(name) {
    this.view=name;
    this.angle=fixed[name];
    this.elevation=0;
    this.zoom=name==='portrait'?this.portraitZoom:1;
    this.center.set(0,name==='portrait'?1.503:.858,name==='portrait'?.01:-.045);
    this.project();
    this.invalidate();
  }
  fit(){
    this.zoom=1;
    this.center.set(0,.858,-.045);
    if(this.view==='portrait')this.view='front';
    this.project();
    this.invalidate();
  }
  project() {
    // Give the jump room above the ears, also at oblique camera angles.
    const span=(this.base+(this.jumping ? .18 : 0))/this.zoom, cam=this.camera;
    this.pixel=span/this.visible;
    cam.top=span*.5;
    cam.bottom=cam.top-this.pixel*this.h;
    cam.right=this.w*this.pixel*.5;
    cam.left=-cam.right;
    cam.updateProjectionMatrix();
    cam.position.setFromSphericalCoords(4,Math.PI/2-this.elevation,this.angle).add(this.center);
    cam.lookAt(this.center);
    cam.updateMatrixWorld(true);
    this.right.setFromMatrixColumn(cam.matrixWorld,0);
    this.up.setFromMatrixColumn(cam.matrixWorld,1);
  }
  move(dx,dy) {
    this.view='';
    this.center.addScaledVector(this.right,-dx*this.pixel).addScaledVector(this.up,dy*this.pixel);
    this.center.x=clamp(this.center.x,-1,1);
    this.center.y=clamp(this.center.y,-.35,2.1);
    this.center.z=clamp(this.center.z,-1,1);
    this.invalidate();
  }
  orbit(a,e) {
    this.view='';
    this.angle=(this.angle+a)%(Math.PI*2);
    this.elevation=clamp(this.elevation+e,-1.47,1.47);
    this.impulse(-a*1.52,e*1.35);
    this.project();
    this.invalidate();
  }
  magnify(factor,x=this.w/2,y=this.visible/2) {
    this.view='';
    const previous=this.zoom;
    this.zoom=clamp(previous*factor,.5,9);
    this.project();
    this.move((1-this.zoom/previous)*(x-this.w/2),(1-this.zoom/previous)*(y-this.visible/2));
  }
  setSpin(value) {
    this.spin=!!value;
    if(this.spin)this.view='';
    this.spinChange(this.spin);
    this.invalidate();
  }
  listeners() {
    const c=this.canvas, area=c.parentElement, pointers=this.pointers;
    const pair=()=>{
      const [a,b]=[...pointers.values()];
      return {x:(a.x+b.x)*.5,y:(a.y+b.y)*.5,d:Math.max(1,Math.hypot(a.x-b.x,a.y-b.y))};
    };
    const relative=e=>{
      const r=c.getBoundingClientRect();
      return {x:e.clientX-r.left,y:e.clientY-r.top};
    };
    c.addEventListener('contextmenu',e=>e.preventDefault());
    c.addEventListener('dblclick',e=>{ e.preventDefault();this.fit() });
    c.addEventListener('wheel',e=>{
      const p=relative(e);
      e.preventDefault();
      const delta=e.deltaMode===1?e.deltaY*16:e.deltaY;
      this.magnify(Math.exp(clamp(-delta*.0013,-.55,.55)),p.x,p.y);
    },{passive:false});
    c.addEventListener('pointerdown',e=>{
      if(pointers.size>=2)return;
      c.setPointerCapture(e.pointerId);
      this.setSpin(false);
      const q=relative(e);
      pointers.set(e.pointerId,q);
      this.pan=e.shiftKey||e.button!==0||pointers.size>1;
      this.click=this.pan?null:q;
      area.className=this.pan?'pan':'drag';
    });
    c.addEventListener('pointermove',e=>{
      const q=relative(e);
      if(!pointers.has(e.pointerId)){
        if(!pointers.size)area.className=this.guides.closest(q.x,q.y)?'pick':'';
        return;
      }
      const previous=pointers.get(e.pointerId), start=pointers.size===2?pair():null;
      pointers.set(e.pointerId,q);
      if(this.click&&Math.hypot(this.click.x-q.x,this.click.y-q.y)>3)this.click=null;
      if(start){
        const end=pair();
        this.impulse((end.x-start.x)/115,(end.y-start.y)/95);
        this.magnify(end.d/start.d,start.x,start.y);
        this.move(end.x-start.x,end.y-start.y);
      }else if(!this.click) {
        const dx=q.x-previous.x,dy=q.y-previous.y;
        if(this.pan||e.shiftKey){this.impulse(dx/115,dy/95);this.move(dx,dy)}
        else this.orbit(-dx*.009,dy*.007);
      }
    });
    const up=e=>{
      if(!pointers.has(e.pointerId))return;
      pointers.delete(e.pointerId);
      if(e.type==='pointerup'&&this.click){
        const name=this.guides.closest(this.click.x,this.click.y,e.pointerType==='touch'?16:9);
        if(name)this.choose(name);
      }
      this.click=null;
      this.pan=false;
      area.className=pointers.size?'drag':'';
      this.invalidate();
    };
    for(const ev of ['pointerup','pointercancel','lostpointercapture'])c.addEventListener(ev,up);
  }
}
