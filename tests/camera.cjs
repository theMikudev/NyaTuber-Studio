/** Run with Node and Playwright. All page resources are fulfilled in memory.
 * Chromium supplies two synthetic video sources. No physical camera is used.
 */
const {chromium}=require('playwright');
const fs=require('node:fs');
const path=require('node:path');
const assert=require('node:assert/strict');
const read=name=>fs.readFileSync(path.resolve(__dirname,'../web',name),'utf8');
const out=process.argv[2]&&path.resolve(process.argv[2]);
if(out)fs.mkdirSync(out,{recursive:true});
const css=read('studio.css')+'\n'+read('camera.css');
const template=read('index.html');
const policy=template.match(/<meta[^>]+http-equiv="Content-Security-Policy"[^>]+>/)?.[0]||'';
let header=template.match(/<header id="mast">[\s\S]+?<\/header>/)?.[0]||'<header id="mast"></header>';
if(!header.includes('id="camera"'))header=header.replace('</nav>','<button id="camera"><svg viewBox="0 0 24 24"><path d="M4 5H15V19H4ZM15 9L21 6V18L15 15"/></svg><span>Kamera</span></button></nav>');
const code=read('camera.js').replace('export function initCamera','function initCamera');
const html='<!doctype html><html lang="de"><head><meta charset="utf-8">'+policy+'<style>'+css+'</style></head>'+
  '<body>'+header+'<main><section class="stage" id="stage"><div id="surface"></div></section><aside id="inspector"></aside></main>'+
  '<script src="/cam-test.js"></script></body></html>';
const testScript=code+'\nwindow.signals=[];window.cameraControl=initCamera(document.querySelector("#camera"),(x,y)=>signals.push([x,y]));';
const options={headless:true,args:['--use-fake-device-for-media-stream=device-count=2','--use-fake-ui-for-media-stream']};
if(fs.existsSync('/usr/bin/chromium'))options.executablePath='/usr/bin/chromium';
(async()=>{
  const browser=await chromium.launch(options);
  try{
    const origin='https://studio.test/';
    const context=await browser.newContext({viewport:{width:1080,height:755}});
    const unknown=[],errors=[];
    await context.route('**/*',route=>{
      if(route.request().url()===origin)return route.fulfill({contentType:'text/html',body:html});
      if (route.request().url()===origin+'cam-test.js')return route.fulfill({contentType:'text/javascript',body:testScript});
      unknown.push(route.request().url());return route.abort();
    });
    const page=await context.newPage();
    page.setDefaultTimeout(7500);
    page.on('pageerror',err=>{errors.push(String(err));console.error(err)});
    page.on('console',m=>{if(m.type()==='error')console.error(m.text())});
    await page.addInitScript(()=>{
      window.calls=[];window.tracks=[];window.action='normal';
      const devices=navigator.mediaDevices;
      const original=devices.getUserMedia.bind(devices);
      devices.getUserMedia=async constraints=>{
        calls.push(constraints);
        if(action==='deny')throw new DOMException('Denied','NotAllowedError');
        if(action==='missing')throw new DOMException('Unavailable','NotFoundError');
        if(action==='wait')await new Promise(r=>window.resolveCamera=r);
        const stream=await original(constraints);
        tracks.push(...stream.getTracks());return stream;
      };
    });
    await page.goto(origin);
    const click=selector=>page.locator(selector).click();
    const shot=async label=>{if(out)await page.screenshot({path:path.resolve(out,label+'.png')})};
    const live=()=>page.waitForFunction(()=>document.querySelector('#cam-status').textContent==='Live'&&document.querySelector('video').videoWidth>0);
    const ended=()=>page.waitForFunction(()=>tracks.every(t=>t.readyState==='ended')&&!document.querySelector('video').srcObject);
    assert(await page.evaluate(()=>window.isSecureContext));
    assert.equal(await page.evaluate(()=>calls.length),0);
    await click('#camera');
    assert.equal(await page.evaluate(()=>calls.length),0);
    await shot('off');
    await click('#cam-toggle');await live();
    await page.waitForFunction(()=>document.querySelector('#cam-device').options.length>=3);
    const count=await page.locator('#cam-device option').count();
    const test=await page.evaluate(()=>{
      const video=document.querySelector('video');
      return {audio:video.srcObject.getAudioTracks().length,video:video.srcObject.getVideoTracks().length,
        mirrored:getComputedStyle(video).transform.startsWith('matrix(-1'),muted:video.muted,signals:signals.length};
    });
    assert.deepEqual(test,{audio:0,video:1,mirrored:true,muted:true,signals:0});
    await click('#cam-response');
    await page.waitForFunction(()=>signals.length>0);
    assert(await page.evaluate(()=>signals.flat().every(n=>Number.isFinite(n)&&Math.abs(n)<=.12)));
    await shot('live');
    const before=await page.locator('#cam-device').inputValue();
    const next=await page.evaluate(()=>Array.from(document.querySelector('#cam-device').options).find(o=>o.value&&!o.selected).value);
    assert.notEqual(before,next);
    await page.selectOption('#cam-device',next);await live();
    assert(await page.evaluate(()=>tracks.length===2&&tracks[0].readyState==='ended'&&tracks[1].readyState==='live'));
    await click('#cam-toggle');await ended();
    assert(await page.evaluate(()=>!document.querySelector('#cam-follow').checked));
    console.log('PASS fake webcam, offline preview, video only, mirrored, opt-in local motion, device switch and stop');
    await page.evaluate(()=>window.action='deny');await click('#cam-toggle');
    assert.match(await page.locator('#cam-message').textContent(),/verweigert/);
    await shot('denied');
    await page.evaluate(()=>window.action='missing');await click('#cam-toggle');
    assert.match(await page.locator('#cam-message').textContent(),/Keine Kamera/);
    await page.evaluate(()=>window.action='wait');await click('#cam-toggle');
    await page.waitForFunction(()=>!!window.resolveCamera);await click('#cam-close');
    await page.evaluate(()=>resolveCamera());
    await page.waitForFunction(()=>tracks.length===3&&tracks.at(-1).readyState==='ended');
    await page.evaluate(()=>window.action='normal');
    await click('#camera');await click('#cam-toggle');await live();
    await page.keyboard.press('Escape');await ended();
    assert(await page.locator('#cam-panel').isHidden());
    await click('#camera');await click('#cam-toggle');await live();
    await page.evaluate(()=>document.body.classList.add('clean'));await ended();
    await page.evaluate(()=>document.body.classList.remove('clean'));
    assert(await page.locator('#cam-panel').isHidden());
    console.log('PASS denied, absent, late permission cancellation, escape and clean view');
    await click('#camera');await click('#cam-toggle');await live();
    const widths=[];
    for(const [width,height] of [[1440,900],[940,640],[393,852],[320,640],[720,366]]){
      await page.setViewportSize({width,height});
      const fit=await page.evaluate(()=>{
        const rect=s=>document.querySelector(s).getBoundingClientRect();
        const panel=rect('#cam-panel'),stage=rect('#stage');
        return {privacy:rect('.cam-note').bottom<=panel.bottom,panel:panel.top>=stage.top-.1&&panel.right<=stage.right+.1&&panel.left>=stage.left-.1&&panel.bottom<=stage.bottom+.1,
          horizontal:document.documentElement.scrollWidth<=innerWidth,header:rect('.head-actions').right<=innerWidth};
      });
      widths.push({width,height,...fit});
      await shot('size-'+width);
    }
    await page.evaluate(()=>window.dispatchEvent(new Event('pagehide')));await ended();
    assert(await page.evaluate(()=>calls.every(item=>item.audio===false)));
    await page.reload();assert.equal(await page.evaluate(()=>calls.length),0);
    await page.addInitScript(()=>Object.defineProperty(navigator,'mediaDevices',{value:undefined}));
    await page.reload();await click('#camera');
    assert(await page.locator('#cam-toggle').isDisabled());
    assert.match(await page.locator('#cam-message').textContent(),/unterstützt/);
    const report={browser:browser.version(),fakeDevices:count-1,requestOnOpen:false,switched:true,preview:test,
      localMotion:true,permissionErrors:true,lateGrantStopped:true,noCaptureOnReload:true,unsupported:true,widths,unknown,errors};
    if(out)fs.writeFileSync(path.resolve(out,'report.json'),JSON.stringify(report,null,2));
    console.log(JSON.stringify(report));
    assert.deepEqual(errors,[]);assert.deepEqual(unknown,[]);
    assert(widths.every(item=>item.panel&&item.privacy&&item.horizontal&&item.header));
  }finally{await browser.close()}
})().catch(err=>{console.error(err);process.exitCode=1});
