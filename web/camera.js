// The only input is the explicitly selected video stream. No microphone,
// network, recordings, biometric landmarks or persistent device identifiers.
function release(stream) {
  for(const track of stream?.getTracks()||[])track.stop();
}

function explain(error) {
  switch(error?.name){
    case 'NotAllowedError':
    case 'SecurityError':
      return 'Zugriff verweigert. Erlaube den Kamerazugriff in den Datenschutz­einstellungen und versuche es erneut.';
    case 'NotFoundError':
    case 'DevicesNotFoundError':
      return 'Keine Kamera gefunden. Schließe eine Kamera an und versuche es erneut.';
    case 'OverconstrainedError':
      return 'Diese Kamera ist nicht mehr verfügbar. Wähle eine andere Kamera.';
    case 'NotReadableError':
    case 'TrackStartError':
      return 'Kamera belegt oder nicht erreichbar. Schließe andere Kamera-Apps und versuche es erneut.';
    default:
      return 'Kamera konnte nicht starten. Prüfe Gerät und Freigabe und versuche es erneut.';
  }
}

// Estimate a small, bounded impulse from global optical flow. Keep only the
// immediately preceding 48 × 32 luminance samples in memory. All intermediate
// data stays private to this function and is cleared on stop.
function followMotion(video,send,onError) {
  const width=48,height=32,canvas=document.createElement('canvas');
  canvas.width=width;canvas.height=height;
  const ctx=canvas.getContext('2d',{alpha:false,willReadFrequently:true});
  const useVideo=typeof video.requestVideoFrameCallback==='function';
  const after=cb=>useVideo?video.requestVideoFrameCallback(cb):requestAnimationFrame(cb);
  let frame=0,last=-Infinity,previous=new Float32Array(width*height),current=previous.slice();
  let stopped=false,initialized=false;
  function sample() {
    ctx.drawImage(video,0,0,width,height);
    const rgba=ctx.getImageData(0,0,width,height).data;
    let mean=0;
    for(let i=0;i<current.length;i++){
      const j=4*i;
      current[i]=.299*rgba[j]+.587*rgba[j+1]+.114*rgba[j+2];
      mean+=current[i]-previous[i];
    }
    mean/=current.length;
    if(initialized){
      let xx=1200,xy=0,yy=1200,xt=0,yt=0,moving=0;
      for(let y=1;y<height-1;y++)for(let x=1;x<width-1;x++){
        const i=y*width+x;
        const t=previous[i]-current[i]+mean;
        if(Math.abs(t)<5)continue;
        const dx=.25*(current[i+1]-current[i-1]+previous[i+1]-previous[i-1]);
        const dy=.25*(current[i+width]-current[i-width]+previous[i+width]-previous[i-width]);
        moving++;xx+=dx*dx;xy+=dx*dy;yy+=dy*dy;xt+=dx*t;yt+=dy*t;
      }
      if(moving>12){
        const det=xx*yy-xy*xy;
        const vx=(xt*yy-yt*xy)/det,vy=(yt*xx-xt*xy)/det;
        const scale=.118*Math.min(1,moving/92);
        // Match the horizontal direction of the mirrored preview.
        if(Math.hypot(vx,vy)>.044)send(-scale*Math.tanh(vx),scale*Math.tanh(vy));
      }
    }
    [current,previous]=[previous,current];
    initialized=true;
  }
  function tick(time){
    if(stopped)return;
    if(time-last>=80&&video.readyState>=2){
      try{sample()}catch{onError();return}
      last=time;
    }
    if(!stopped)frame=after(tick);
  }
  frame=after(tick);
  return ()=>{
    stopped=true;
    if(useVideo)video.cancelVideoFrameCallback(frame);else cancelAnimationFrame(frame);
    previous.fill(0);current.fill(0);canvas.width=canvas.height=0;
  };
}

export function initCamera(button,onImpulse) {
  const stage=document.getElementById('stage');
  const media=navigator.mediaDevices;
  const available=!!(window.isSecureContext&&media?.getUserMedia);
  const panel=document.createElement('section');
  panel.id='cam-panel';
  panel.hidden=true;
  panel.setAttribute('aria-labelledby','cam-title');
  panel.innerHTML=`
    <div class="cam-header">
      <h2 id="cam-title">Kamera</h2>
      <span id="cam-status" role="status">Aus</span>
      <button type="button" id="cam-close" aria-label="Kamera stoppen und schließen" title="Kamera stoppen und schließen (Esc)">
        <svg aria-hidden="true" viewBox="0 0 24 24"><path d="M6 6l12 12M6 18 18 6"/></svg>
      </button>
    </div>
    <div id="cam-view">
      <svg aria-hidden="true" viewBox="0 0 48 48"><path d="M10 15h18a3 3 0 0 1 3 3v12a3 3 0 0 1-3 3H10a3 3 0 0 1-3-3V18a3 3 0 0 1 3-3ZM31 21l10-6v18l-10-6M6 7l36 34"/></svg>
      <video id="cam-video" muted playsinline disablepictureinpicture disableremoteplayback aria-label="Gespiegelte Kameravorschau" hidden></video>
    </div>
    <div id="cam-controls">
      <label class="cam-device-label" for="cam-device">Videoquelle</label>
      <select id="cam-device"><option value="">Standardkamera</option></select>
      <label class="switch" id="cam-response" title="Bewegungen im gesamten Bild geben der Figur einen leichten Impuls. Keine Gesichtserkennung.">
        <input id="cam-follow" type="checkbox" disabled><i></i>Auf Bewegung reagieren
      </label>
      <p id="cam-message" role="alert" hidden></p>
      <button type="button" id="cam-toggle">Kamera starten</button>
    </div>
    <p class="cam-note" title="Das Kamerabild bleibt lokal. Mikrofon und Aufzeichnung sind deaktiviert.">Lokal · Kein Mikrofon · Kein Mitschnitt</p>`;
  stage.append(panel);
  const find=id=>panel.querySelector('#cam-'+id);
  const select=find('device'),toggle=find('toggle'),closeBtn=find('close'),status=find('status');
  const message=find('message'),follow=find('follow'),video=find('video');
  const canReact=typeof onImpulse==='function';
  find('response').hidden=!canReact;
  video.muted=true;
  let active=null,opening=false,serial=0,listRequest=0,endMotion=null;
  button.setAttribute('aria-controls',panel.id);
  button.setAttribute('aria-expanded','false');
  if(!button.getAttribute('aria-label'))button.setAttribute('aria-label','Kameravorschau');
  function note(text=''){
    message.textContent=text;message.hidden=!text;
  }
  function state(label){
    const live=!!active;
    status.textContent=label;
    button.dataset.capture=panel.dataset.capture=live?'live':opening?'pending':'off';
    toggle.textContent=live?'Kamera stoppen':opening?'Abbrechen':'Kamera starten';
    toggle.disabled=!available;
    select.disabled=!available||opening||select.options.length<2;
    follow.disabled=!live;
    video.hidden=!live;
    closeBtn.title=live?'Kamera stoppen und schließen (Esc)':'Schließen (Esc)';
  }
  function stopMotion(){
    endMotion?.();endMotion=null;
    follow.checked=false;
  }
  function motion(){
    if(!active||!canReact||!follow.checked){stopMotion();return}
    endMotion?.();
    endMotion=followMotion(video,onImpulse,()=>{
      stopMotion();
      note('Die Bewegungserkennung ist hier nicht verfügbar. Die Vorschau bleibt aktiv.');
    });
  }
  function stop(text=''){
    serial++;
    stopMotion();
    const old=active;active=null;opening=false;
    video.pause();video.srcObject=null;release(old);
    state('Aus');note(text);
  }
  async function devices(){
    if(!available||panel.hidden||!media.enumerateDevices)return;
    const token=++listRequest;
    let all;
    try{all=await media.enumerateDevices()}catch{return}
    if(token!==listRequest||panel.hidden)return;
    const chosen=active?.getVideoTracks()[0]?.getSettings?.().deviceId||select.value;
    select.replaceChildren(new Option('Standardkamera',''));
    const seen=new Set();
    for(const device of all){
      if(device.kind!=='videoinput'||!device.deviceId||seen.has(device.deviceId))continue;
      seen.add(device.deviceId);
      select.add(new Option(device.label||'Kamera '+seen.size,device.deviceId));
    }
    select.value=seen.has(chosen)?chosen:'';
    select.disabled=opening||!seen.size;
  }
  async function start(){
    if(!available||opening||panel.hidden)return;
    const choice=select.value,react=follow.checked;
    stop();
    const token=serial;
    opening=true;state('Startet');
    const constraints={width:{ideal:640},height:{ideal:400},frameRate:{ideal:24,max:30}};
    if(choice)constraints.deviceId={exact:choice};else constraints.facingMode={ideal:'user'};
    let stream;
    try{
      stream=await media.getUserMedia({video:constraints,audio:false});
      if(token!==serial){release(stream);return}
      const track=stream.getVideoTracks()[0];
      if(!track||track.readyState==='ended')throw new Error('No video');
      active=stream;
      track.addEventListener('ended',()=>{
        if(token!==serial)return;
        stop('Kamera getrennt. Wähle bei Bedarf ein anderes Gerät.');
        devices();
      });
      track.addEventListener('mute',()=>{if(token===serial)state('Pausiert')});
      track.addEventListener('unmute',()=>{if(token===serial)state('Live')});
      video.srcObject=stream;
      video.muted=true;
      await video.play();
      if(token!==serial){release(stream);return}
      opening=false;
      state(track.muted?'Pausiert':'Live');
      if(react){follow.checked=true;motion()}
      devices();
    }catch(error){
      if(stream&&stream!==active)release(stream);
      if(token!==serial)return;
      stop(explain(error));
      if(error.name==='OverconstrainedError')select.value='';
      devices();
    }
  }
  function open(){
    panel.hidden=false;
    stage.classList.add('cam-open');
    button.setAttribute('aria-expanded','true');
    state('Aus');
    if(!available)note(window.isSecureContext?'Diese Umgebung unterstützt keine Kamera.':'Die Kamera benötigt eine sichere Verbindung oder eine lokale App.');
    else devices();
    (available?toggle:closeBtn).focus({preventScroll:true});
  }
  function close(restore=false){
    if(panel.hidden)return;
    stop();
    listRequest++;
    select.replaceChildren(new Option('Standardkamera',''));
    panel.hidden=true;
    stage.classList.remove('cam-open');
    button.setAttribute('aria-expanded','false');
    if(restore)button.focus({preventScroll:true});
  }
  button.addEventListener('click',()=>panel.hidden?open():close(true));
  closeBtn.addEventListener('click',()=>close(true));
  toggle.addEventListener('click',()=>active||opening?stop():start());
  select.addEventListener('change',()=>{if(active)start();else note()});
  follow.addEventListener('change',motion);
  media?.addEventListener?.('devicechange',devices);
  document.addEventListener('keydown',e=>{
    if(!panel.hidden&&e.key==='Escape'){
      e.stopPropagation();e.preventDefault();close(true);
    }
  },true);
  // A camera must never be silently active behind the clean output view.
  new MutationObserver(()=>{if(document.body.classList.contains('clean'))close()})
    .observe(document.body,{attributes:true,attributeFilter:['class']});
  document.getElementById('reset')?.addEventListener('click',()=>close());
  window.addEventListener('pagehide',()=>close());
  window.addEventListener('beforeunload',()=>close());
  return {close:()=>close(),stop:()=>stop()};
}
