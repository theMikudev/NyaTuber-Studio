import {initCamera} from './camera.js';
import * as T from 'three';
import eyeMotion from './eye-motion.json';
import eyeDirections from './eye-directions.json';
import {loadAOI} from './model.js';
import {Navigation} from './navigation.js';
import {CatMotion,motionGroups} from './motion.js';
import {Guides,Eyelids,Mouth,applyPose,bodyFields,faceFields,sounds,moods,poses,getPreset,groups} from './rig.js';

const $=id=>document.getElementById(id);
const buttons=what=>[...document.querySelectorAll('button[data-'+what+']')];
const bind=(what,fn)=>buttons(what).forEach(btn=>btn.onclick=()=>fn(btn.dataset[what]));
const press=(what,wanted)=>buttons(what).forEach(btn=>btn.setAttribute('aria-pressed',String(btn.dataset[what]===wanted)));
const show=(id,visible)=>$(id).hidden=!visible;
let toastTimer;
function notify(text){
  $('toast').textContent=text;
  show('toast',true);
  clearTimeout(toastTimer);
  toastTimer=setTimeout(()=>show('toast',false),2500);
}
function report(error) {
  console.error(error);
  $('loading').textContent='Die 3D-Ansicht konnte nicht starten. Bitte prüfe WebGL 2 und die Hardwarebeschleunigung oder öffne ein anderes Modell.';
  show('loading',true);
  $('save').disabled=true;
}

function slider(parent,key,label,min,max,unit=' %',onChange,initial=0) {
  const box=document.createElement('div'), tag=document.createElement('label');
  const input=document.createElement('input'), output=document.createElement('output');
  input.id='control-'+key.replaceAll('.','-');
  input.type='range';input.min=min;input.max=max;input.setAttribute('aria-label',label);
  box.className='slider';tag.htmlFor=input.id;
  output.setAttribute('for',input.id);
  tag.append(label,output);box.append(tag,input);parent.append(box);
  const paint=value=>{
    const f=n=>100*(n-min)/(max-min);
    const start=f(Math.min(0,value))+'%',end=f(Math.max(0,value))+'%';
    input.value=value;
    output.textContent=String(value).replace('-','−')+unit;
    input.setAttribute('aria-valuetext',output.textContent);
    input.style.setProperty('--paint','linear-gradient(90deg, #dce3eb '+start+', #0facb9 '+start+', #0facb9 '+end+', #dce3eb '+end+')');
  };
  input.oninput=()=>{const x=input.valueAsNumber;paint(x);onChange(x)};
  input.ondblclick=()=>{paint(initial);onChange(initial)};
  return paint;
}

function main(bytes,native=false){
  const canvas=$('figure'), overlay=$('guides'), area=$('surface'), scene=new T.Scene();
  const floor=document.createElement('div');
  floor.id='floor';area.prepend(floor);
  const renderer=new T.WebGLRenderer({canvas,alpha:true,antialias:true,preserveDrawingBuffer:true,powerPreference:'high-performance'});
  renderer.setClearColor(0,0);
  renderer.debug.onShaderError=(gl,program,vertex,fragment)=>{
    throw Error([gl.getProgramInfoLog(program),gl.getShaderInfoLog(vertex),gl.getShaderInfoLog(fragment)].join('\n'));
  };
  const model=loadAOI(scene,bytes);
  const guides=new Guides(overlay,model);
  const motion=new CatMotion();
  initCamera($('camera'),(x,y)=>motion.gesture(x,y));
  const state={motion,lids:new Eyelids(),mouth:new Mouth(),axes:new Map(),bone:'head',tab:'body',clean:false};
  const paint={},axes=[];
  const dirty=()=>{state.changed=true;queue()};
  let pending=false,previous=0,idleOnly=false;
  function queue(loop=false){
    if(!loop)idleOnly=false;
    if(!pending){
      idleOnly=loop;
      pending=true;
      requestAnimationFrame(time=>{
        pending=false;
        if(idleOnly&&time-previous<15){queue(true);return}
        try{draw(time)}catch(error){report(error)}
      });
    }
  }
  const nav=new Navigation(canvas,guides,queue,chooseBone,spin=>{
    $('spin').setAttribute('aria-pressed',String(spin));
    $('spin').querySelector('use').setAttribute('href',spin?'#i-pause':'#i-orbit');
    const text=spin?'Drehung anhalten':'Automatisch drehen';
    $('spin').title=text+' (Leertaste)';
    $('spin').setAttribute('aria-label',text);
  },(x,y)=>motion.gesture(x,y));

  function setup() {
    if(state.changed) {
      applyPose(model,state);
      state.changed=false;
    }
    const rig=state.tab==='rig'&&!state.clean;
    model.chosen.value=(rig&&$('heat').checked)?model.bones.indexOf(model.byName.get(state.bone)):-1;
    model.outline.visible=$('ink').checked;
    nav.jumping=motion.loop;
    nav.project();
    return rig&&$('skeleton').checked;
  }
  let previousView='';
  // Step down supersampling on sustained GPU pressure. A long streak of
  // smooth frames is required to restore it, so short stalls don't flicker.
  let economical=false,pressure=0,stable=0;
  function quality(live,elapsed){
    if(!live||elapsed<=0||document.hidden){pressure=stable=0;return}
    pressure=elapsed>30?pressure+1:Math.max(0,pressure-2);
    stable=elapsed<20?stable+1:0;
    if(!economical&&pressure>=12) economical=true;
    else if(economical&&stable>=180) economical=false;
    else return;
    pressure=stable=0;
  }
  const floorOrigin=new T.Vector3(0,.015,.017),projected=new T.Vector3();
  const busy=(id,value)=>{
    const el=$(id),next=String(value);
    if(el.getAttribute('aria-busy')!==next)el.setAttribute('aria-busy',next);
  };
  function draw(time){
    if(nav.spin)nav.angle=(nav.angle+Math.min((time-previous)*.001,.115)*.61)%(2*Math.PI);
    const elapsed=time-previous;
    previous=time;
    const moving=motion.active&&!document.hidden;
    if(moving){motion.advance(time);state.changed=true}
    const idle=state.tab!=='face'&&state.mood&&!state.face['Blink.L']&&!state.face['Blink.R'];
    if(state.lids.idle(idle?motion.blinkAge:null))state.changed=true;
    const expression=state.lids.active||state.mouth.active;
    const justFace=expression&&!state.changed;
    if(expression){
      state.lids.advance(time,50);
      state.mouth.advance(time);
      state.changed=true;
    }
    busy('blink',state.lids.active&&!state.lids.solo&&!state.lids.wave);
    busy('detail-pulse',state.lids.solo);
    busy('detail-wave',state.lids.wave);
    busy('mood-label',state.mouth.active);
    const showRig=setup();
    const live=moving||nav.spin;
    quality(live,elapsed);
    const preview=(live||nav.pointers.size>0)&&nav.zoom<1.65&&!showRig&&model.chosen.value<0;
    if(lowResolution!==(live&&economical))sizeCanvas(live&&economical);
    model.detail(preview);
    const signature=preview?'preview':[nav.angle,nav.elevation,nav.zoom,nav.center.x,nav.center.y,nav.center.z,
      model.chosen.value,model.outline.visible,canvas.width,canvas.height].join(',');
    const patch=!preview&&!motion.loop&&justFace&&signature===previousView&&(state.lids.active||state.mouth.active)&&
      !state.axes.size&&nav.angle===0&&nav.elevation===0;
    if(patch) model.renderFace(renderer,nav.camera);
    else renderer.render(scene,nav.camera);
    previousView=signature;
    if(overlay.hidden===showRig)overlay.hidden=!showRig;
    guides.render(nav.camera,nav.w,nav.h,showRig?state.bone:null);
    if(!state.clean) {
      const o=projected.copy(floorOrigin).project(nav.camera);
      const air=motion.step?.height||0;
      floor.style.opacity=String(1-3.7*air);
      if(floor.hidden!==(nav.elevation<-.1))floor.hidden=nav.elevation<-.1;
      floor.style.left=(o.x+1)*nav.w/2+'px';
      floor.style.top=(1-o.y)*nav.h/2+'px';
      floor.style.width=(.635-.76*air)/nav.pixel+'px';
      floor.style.height=(.070+.29*Math.max(0,Math.sin(nav.elevation)))/nav.pixel+'px';
      const text=Math.round(nav.zoom*100)+' %';
      if($('zoom-value').textContent!==text)$('zoom-value').textContent=text;
      if(state.currentView!==nav.view){state.currentView=nav.view;press('view',nav.view)}
    }
    if(!$('loading').hidden) show('loading',false);
    if(nav.spin||state.lids.active||state.mouth.active)queue();
    else if(moving)queue(true);
  }
  let lowResolution=false;
  function sizeCanvas(low) {
    lowResolution=low;
    const dpr=devicePixelRatio||1;
    const scale=low?Math.min(1.4,dpr,Math.sqrt(2.4e6/(nav.w*nav.h))):
      Math.min(2.15,Math.max(1.45,dpr),Math.sqrt(4.5e6/(nav.w*nav.h)));
    const width=Math.round(nav.w*scale),height=Math.round(nav.h*scale);
    if(canvas.width!==width||canvas.height!==height) {
      previousView='';
      renderer.setSize(width,height,false);
      overlay.width=width;overlay.height=height;
    }
  }
  function resize(){
    nav.resize();
    sizeCanvas(lowResolution);
    queue();
  }
  function save() {
    // Draw the same view at export resolution, without the 2D studio chrome.
    const scale=2400/Math.max(nav.w,nav.h);
    $('save').disabled=true;
    try {
      setup();
      model.detail(false);
      renderer.setSize(Math.round(nav.w*scale),Math.round(nav.h*scale),false);
      renderer.render(scene,nav.camera);
      canvas.toBlob(blob=>{
        $('save').disabled=false;
        if(!blob){notify('PNG konnte nicht erstellt werden');return}
        fetch('/snapshot.png',{method:'POST',body:blob}).then(response=>{
          if(!response.ok)notify('PNG konnte nicht gespeichert werden.');
        }).catch(()=>notify('PNG konnte nicht gespeichert werden.'));
      },'image/png');
    }catch(error){
      console.error(error);
      $('save').disabled=false;
      notify('PNG konnte nicht erstellt werden');
    }finally{resize()}
  }
  function selectTab(tab) {
    state.tab=tab;
    for(const button of buttons('tab')){
      const active=button.dataset.tab===tab;
      button.setAttribute('aria-selected',String(active));
      button.tabIndex=active?0:-1;
      show(button.getAttribute('aria-controls'),active);
    }
    area.className='';
    queue();
  }
  function chooseBone(key) {
    state.bone=key;
    $('bone').value=key;
    const angles=state.axes.get(key)||[0,0,0];
    axes.forEach((f,i)=>f(angles[i]));
    $('bone-reset').disabled=!angles.some(x=>x!==0);
    queue();
  }
  function setAxis(index,value) {
    const angles=state.axes.get(state.bone)||[0,0,0];
    motion.joint(state.bone,index,value-angles[index]);
    angles[index]=value;
    if(angles.some(x=>x!==0))state.axes.set(state.bone,angles);
    else state.axes.delete(state.bone);
    $('bone-reset').disabled=!state.axes.has(state.bone);
    dirty();
  }
  function setPaper(key) {
    $('stage').dataset.paper=key;
    press('paper',key);
  }
  function updateMood(key,faceOnly=false) {
    state.mood=key;
    press('mood',key);
    $('mood-label').textContent=buttons('mood').find(b=>b.dataset.mood===key)?.title||'Angepasst';
    press('sound',state.face.sound);
    if(faceOnly)queue();else dirty();
  }
  function setMood(key) {
    state.face=getPreset(key,faceFields,moods,{relax:0,sound:'AA'});
    state.lids.to(state.face);
    state.mouth.to(state.face);
    for(const [name] of faceFields)paint[name](state.face[name]);
    updateMood(key);
  }
  function setPose(key) {
    const before=state.body;
    state.pose=key;
    state.axes.clear();
    chooseBone(state.bone);
    press('pose',key);
    state.body=getPreset(key,bodyFields,poses);
    if(before){
      for(const [name] of bodyFields)motion.control(name,state.body[name]-before[name]);
      motion.gesture(key==='stage'?.61:key==='wave'?-.52:.38,key==='rest'?-.94:.88);
    }
    for(const [name] of bodyFields)paint[name](state.body[name]);
    setMood(poses[key].mood);
  }
  function setView(key) {
    nav.setSpin(false);
    nav.preset(key);
    press('view',key);
  }
  function help(on) {
    show('helpbox',on);
    $('help').setAttribute('aria-expanded',String(on));
  }
  let fade;
  function revealExit() {
    if(!state.clean)return;
    $('exitclean').classList.remove('fade');
    clearTimeout(fade);
    fade=setTimeout(()=>$('exitclean').classList.add('fade'),2100);
  }
  function setClean(on) {
    help(false);state.clean=on;
    document.body.classList.toggle('clean',on);
    show('exitclean',on);
    clearTimeout(fade);
    revealExit();
    resize();
  }
  function reset() {
    if(state.clean)setClean(false);
    help(false);setView('front');
    setPaper('mist');selectTab('body');
    $('skeleton').checked=$('ink').checked=true;
    $('heat').checked=false;show('legend',false);
    state.lids.reset();state.mouth.reset();state.bone='head';setPose('rest');
    motion.reset();showMotion();
    $('motion-levels').open=false;
    for(const group of Object.keys(motionGroups))paint['motion-'+group](100);
    $('wave-slow').checked=false;
    showDirection();
    $('jelly-details').open=false;
    $('detail-side').selectedIndex=$('detail-part').selectedIndex=0;
    showStrength();
    document.querySelector('.inspector-main').scrollTop=0;
    document.querySelector('main').scrollTop=0;
  }
  function showMotion(){
    press('motion',motion.mode);
    $('loop').setAttribute('aria-pressed',String(motion.loop));
    $('loop').title=motion.loop?'Bewegungstest beenden (L)':'Bewegungstest starten (L)';
    const running=motion.mode==='on';
    const label=running?'Bewegung pausieren':'Bewegung abspielen';
    $('motion-toggle').title=label+' (P)';
    $('motion-toggle').setAttribute('aria-label',label);
    $('motion-toggle').querySelector('use').setAttribute('href',running?'#i-pause':'#i-play');
    dirty();
  }
  function changeMotion(mode){motion.modeTo(mode);showMotion()}
  $('loop').onclick=()=>{
    motion.toggleLoop();
    if(motion.loop){
      nav.setSpin(false);
      if(nav.view==='portrait')nav.fit();
    }
    showMotion();
  };
  bind('motion',changeMotion);
  $('motion-toggle').onclick=()=>changeMotion(motion.mode==='on'?'pause':'on');
  for(const [group,code] of Object.entries(motionGroups)){
    paint['motion-'+group]=slider($('motion-sliders'),'motion-'+code,group,0,100,' %',value=>{
      motion.level(group,value/100);dirty();
    },100);
  }
  $('motion-levels').ontoggle=()=>{
    if($('motion-levels').open)$('motion-levels').scrollIntoView({block:'nearest'});
  };
  for(const field of bodyFields) {
    const [key,label,min,max,unit]=field;
    paint[key]=slider($('sheet-body'),key,label,min,max,unit,value=>{
      motion.control(key,value-state.body[key]);state.body[key]=value;dirty();
    });
  }
  for(const field of faceFields) {
    const [key,label,min,max,unit]=field;
    paint[key]=slider($('sheet-face'),key,label,min,max,unit,value=>{
      state.face[key]=value;
      if(key==='brows')state.face.relax=0;
      const lid=key.startsWith('Blink.'),lip=key==='vowel'||key==='smile';
      if(lid)state.lids.to(state.face,{key});
      if(lip)state.mouth.to(state.face,{manual:true});
      updateMood('',lid||lip);
    });
    if(key==='vowel'||key==='smile')$('control-'+key).onchange=()=>{
      state.mouth.to(state.face,{manual:true,release:true});queue();
    };
  }
  const soundsRow=document.createElement('div');
  soundsRow.className='sounds';
  for(const [key,text] of Object.entries(sounds)){
    const btn=document.createElement('button');
    btn.dataset.sound=key;btn.textContent=text;
    btn.title='Mundform '+text;
    btn.setAttribute('aria-label',btn.title);
    soundsRow.append(btn);
  }
  $('sheet-face').append(soundsRow,$('jelly-details'));
  const detailSide=$('detail-side'),detailPart=$('detail-part');
  const directions=eyeDirections.map(mode=>{
    const button=document.createElement('button');
    button.type='button';
    button.dataset.direction=mode.id;
    button.title=mode.name+' · Vorderansicht';
    button.setAttribute('role','radio');
    button.setAttribute('aria-label',mode.name);
    button.innerHTML='<svg aria-hidden="true"><use href="#flow-'+mode.id+'"/></svg>';
    button.onclick=()=>{
      state.lids.setDirection(mode.id);
      showDirection();
      previewEyes(true);
    };
    $('wave-directions').append(button);
    return button;
  });
  function showDirection() {
    for(const [index,button] of directions.entries()) {
      const current=button.dataset.direction===state.lids.direction;
      button.setAttribute('aria-checked',String(current));
      button.tabIndex=current?0:-1;
      if(current)$('wave-name').textContent=eyeDirections[index].name;
    }
  }
  $('wave-directions').onkeydown=event=>{
    const i=directions.indexOf(event.target);
    if(i<0||event.altKey||event.metaKey||event.ctrlKey)return;
    const next={ArrowLeft:i-1,ArrowRight:i+1,ArrowUp:i-4,ArrowDown:i+4,Home:0,End:directions.length-1}[event.key];
    if(next==null)return;
    event.preventDefault();event.stopPropagation();
    const button=directions[(next+directions.length)%directions.length];
    button.focus();button.click();
  };
  $('wave-slow').onchange=()=>{
    state.lids.slow=$('wave-slow').checked;
    previewEyes(true);
  };
  for(const item of eyeMotion){
    const text=item.part.replace('Lagoon','Irisrand').replace('Pupil','Pupille').replace('Ray','Farbstrahl ').replace('Shine','Lichtreflex ');
    detailPart.append(new Option(text,item.part));
  }
  const paintStrength=slider($('detail-slider'),'detail-strength','Stärke',0,100,' %',value=>{
    state.lids.strength(detailSide.value,detailPart.selectedIndex,value/100);dirty();
  },97);
  function showStrength(){
    paintStrength(Math.round(100*state.lids.strength(detailSide.value,detailPart.selectedIndex)));
    if(state.lids.solo){state.lids.stopPulse();dirty()}
  }
  detailSide.onchange=detailPart.onchange=showStrength;
  $('jelly-details').ontoggle=()=>{
    if($('jelly-details').open)$('wave-controls').scrollIntoView({block:'nearest'});
  };
  function previewEyes(all){
    const changed=state.face['Blink.L']||state.face['Blink.R'];
    for(const key of ['Blink.L','Blink.R'])paint[key](state.face[key]=0);
    if(changed)updateMood('');
    if(all)state.lids.fullWave();
    else state.lids.pulse(detailSide.value,detailPart.selectedIndex);
    queue();
  }
  $('detail-pulse').onclick=()=>previewEyes(false);
  $('detail-wave').onclick=()=>previewEyes(true);
  bind('sound',key=>{
    state.face.sound=key;
    if(state.face.vowel===0)paint.vowel(state.face.vowel=75);
    state.mouth.to(state.face);
    updateMood('',true);
  });
  const entries=new Set(model.bones.map(b=>b.name));
  for(const [name,test] of groups){
    const group=document.createElement('optgroup');group.label=name;
    for(const key of entries) if(test.test(key)){
      group.append(new Option(key,key));entries.delete(key);
    }
    if(group.children.length)$('bone').append(group);
  }
  for(const [i,key] of ['X','Y','Z'].entries())
    axes.push(slider($('axes'),key,'Drehung '+key,-45,45,'°',val=>setAxis(i,val)));
  $('bone').onchange=()=>chooseBone($('bone').value);
  $('bone-reset').onclick=()=>{state.axes.delete(state.bone);chooseBone(state.bone);dirty()};
  $('joint-total').textContent=model.bones.length+' Knochen';
  $('rig-note').textContent='Wähle einen Knochen im Modell oder in der Liste. Die Winkel gelten lokal zur aktuellen Pose.';
  $('heat').onchange=()=>{show('legend',$('heat').checked);queue()};
  $('ink').onchange=$('skeleton').onchange=queue;
  $('blink').onclick=()=>{state.lids.to(state.face,{once:true});queue()};
  $('save').onclick=save;
  $('reset').onclick=reset;
  $('clean').onclick=()=>setClean(true);
  $('exitclean').onclick=()=>setClean(false);
  $('help').onclick=()=>help($('helpbox').hidden);
  $('licenses').onclick=async()=>{
    help(false);
    const dialog=$('credits');
    const target=$('license-text');
    dialog.showModal();
    try{
      const data=await fetch('/notices.txt');
      if(!data.ok)throw Error('notices');
      target.textContent=await data.text();
    }catch{target.textContent='Die Lizenzen stehen in docs/THIRD_PARTY.txt im Quellprojekt.'}
  };
  $('spin').onclick=()=>nav.setSpin(!nav.spin);
  $('fit').onclick=()=>nav.fit();
  $('zin').onclick=()=>nav.magnify(1.24);
  $('zout').onclick=()=>nav.magnify(1/1.24);
  bind('view',setView);bind('paper',setPaper);bind('tab',selectTab);
  bind('mood',setMood);bind('pose',setPose);
  document.addEventListener('pointermove',revealExit);
  document.addEventListener('pointerdown',e=>{
    revealExit();
    if(!$('helpbox').hidden&&!e.target.closest('#helpbox,#help'))help(false);
  });
  document.addEventListener('keydown',e=>{
    if($('credits').open||e.ctrlKey||e.altKey||e.metaKey)return;
    const key=e.key.toLowerCase();
    if(key==='escape'){
      if(state.clean)setClean(false);
      else help(false);
      return;
    }
    if(e.target.matches('input,select,textarea'))return;
    if(e.target.matches('[role=tab]')&&['arrowleft','arrowright'].includes(key)){
      const tabs=buttons('tab');
      const next=tabs[(tabs.indexOf(e.target)+(key==='arrowleft'?-1:1)+tabs.length)%tabs.length];
      selectTab(next.dataset.tab);next.focus();e.preventDefault();return;
    }
    if(key===' '&&e.target.matches('button'))return;
    const shortcuts={
      l:()=>{if(!e.repeat)$('loop').click()},b:()=>$('blink').click(),w:()=>previewEyes(true),p:()=>$('motion-toggle').click(),r:reset,h:()=>setClean(!state.clean),f:()=>nav.fit(),' ':()=>nav.setSpin(!nav.spin),
      1:()=>setView('front'),2:()=>setView('side'),3:()=>setView('back'),4:()=>setView('portrait'),
      '+':()=>nav.magnify(1.2),'=':()=>nav.magnify(1.2),'-':()=>nav.magnify(1/1.2),
      arrowleft:()=>nav.orbit(-.12,0),arrowright:()=>nav.orbit(.12,0),
      arrowup:()=>nav.orbit(0,.09),arrowdown:()=>nav.orbit(0,-.09)
    };
    if(Object.hasOwn(shortcuts,key)){e.preventDefault();shortcuts[key]()}
  });
  document.addEventListener('visibilitychange',()=>{motion.last=null;if(document.hidden)nav.setSpin(false);else queue()});
  canvas.addEventListener('webglcontextlost',e=>{
    e.preventDefault();nav.setSpin(false);
    $('load-text').textContent='Grafik wird neu gestartet …';show('loading',true);
  });
  canvas.addEventListener('webglcontextrestored',dirty);
  new ResizeObserver(resize).observe(area);
  window.addEventListener('resize',resize);
  reset();resize();
  if(native){
    // The Rust/Rune window owns primary controls. The child surface owns
    // scene projection, webcam frames and the optional fine-tuning palette.
    const extra=()=>document.body.classList.contains('more');
    const toggle=enabled=>{
      document.body.classList.toggle('more',enabled);
      if(enabled)$('inspector').querySelector('.inspector-main').scrollTop=0;
    };
    let sent='',scheduled=false;
    const publish=()=>{
      scheduled=false;
      const control={};
      for(const [key] of [...bodyFields,...faceFields])control[key]=Math.round(state.body[key]??state.face[key]??0);
      const message=JSON.stringify({
        pose:state.pose,mood:state.mood,motion:motion.mode,loop:motion.loop,tab:state.tab,clean:state.clean,
        camera:$('camera').getAttribute('aria-expanded')==='true',
        live:$('camera').dataset.capture==='live',advanced:extra(),control
      });
      if(sent!==message){sent=message;window.ipc.postMessage('sync:'+message)}
    };
    const sync=()=>{if(!scheduled){scheduled=true;queueMicrotask(publish)}};
    new MutationObserver(sync).observe($('camera'),{attributes:true});
    for(const ev of ['click','keydown','input','change'])document.addEventListener(ev,sync);
    window.nyaDrive=instruction=>{
      const [op,key,amount]=instruction.split(':');
      if(['pose','mood','motion','tab','view','direction','sound'].includes(op)){
        buttons(op).find(button=>button.dataset[op]===key)?.click();
        if(op==='tab'&&key==='rig')toggle(true);
      }else if(op==='control'){
        const slider=$('control-'+key.replaceAll('.','-'));
        if(slider&&Number.isFinite(Number(amount))){
          slider.value=amount;
          slider.dispatchEvent(new Event('input',{bubbles:true}));
        }
      }else if(op==='details'){
        toggle(!extra());
        if(extra()&&state.tab==='face')$('jelly-details').open=true;
        if(extra()&&state.tab==='body')$('motion-levels').open=true;
      }else if(op==='fit'){nav.fit();
      }else if(op==='escape'){
        if(state.clean)setClean(false);
        else if($('camera').getAttribute('aria-expanded')==='true')$('cam-close').click();
        else {toggle(false);help(false)}
      }else if(op==='screen'){
        setClean(!state.clean);
      }else if(op==='camera'){
        toggle(false);$('camera').click();
      }else if(op==='reset'){
        toggle(false);reset();
      }else if(['loop','blink','save','clean','exitclean','detail-wave','motion-toggle','spin','bone-reset'].includes(op)){
        $(op).click();
      }
      sync();
    };
    document.addEventListener('keydown',e=>{
      if(e.key==='Escape'&&!state.clean)toggle(false);
    });
    publish();
  }
}


// Allow only explicit native file selection. The app reloads the view after
// Rust has validated a replacement, preserving the current model on errors.
window.nyaStatus=({kind,note})=>{
  const busy=kind==='loading';
  $('choose').disabled=$('open').disabled=busy;
  if(document.body.classList.contains('empty')){
    $('file-status').textContent=note;
    $('file-status').dataset.kind=kind;
  }else notify(note);
};
function openModel(){window.ipc.postMessage('open')}
$('open').onclick=$('choose').onclick=openModel;
document.addEventListener('keydown',e=>{
  if(e.ctrlKey&&e.key.toLowerCase()==='o'){e.preventDefault();openModel()}
});
async function boot(){
  const response=await fetch('/session.json');
  if(!response.ok)throw Error('Das Studio konnte die Sitzung nicht öffnen.');
  const {name,native}=await response.json();
  document.body.classList.toggle('rune',!!native);
  if(!name){$('choose').focus({preventScroll:true});return}
  $('model-name').textContent=name;
  $('model-name').title=name;
  document.body.classList.remove('empty');
  const data=await fetch('/avatar.glb');
  if(!data.ok)throw Error('Kein Modell geladen.');
  main(new Uint8Array(await data.arrayBuffer()),native);
}
boot().catch(error=>{
  if(document.body.classList.contains('empty'))window.nyaStatus({kind:'error',note:error.message});
  else report(error);
  if(document.body.classList.contains('rune'))window.ipc.postMessage('render-error');
});
