/** Test the exact three embedded resources against a simulated Wry IPC bridge.
 * With a package path, also verify model loading, rendered poses, camera and PNG. */
const fs=require('node:fs');
const path=require('node:path');
const assert=require('node:assert/strict');
const {chromium}=require('playwright');
const source=process.argv[2], out=path.resolve('test-results');
fs.mkdirSync(out,{recursive:true});
const dist=file=>fs.readFileSync(path.resolve(__dirname,'../dist',file));
const base='https://nya.localhost/';
const options={headless:true,args:['--enable-unsafe-swiftshader','--use-fake-device-for-media-stream=device-count=2','--use-fake-ui-for-media-stream']};
if(fs.existsSync('/usr/bin/chromium'))options.executablePath='/usr/bin/chromium';
(async()=>{
  const browser=await chromium.launch(options);
  let name=null, glb, snapshot;
  try{
    const page=await browser.newPage({viewport:{width:1180,height:780}});
    page.setDefaultTimeout(45000);
    const errors=[],calls=[];
    page.on('pageerror',e=>{errors.push(e.message);console.error(e.message)});
    page.on('console',e=>{if(e.type()==='error'){errors.push(e.text());console.error(e.text())}});
    await page.addInitScript(()=>{window.ipc={postMessage:s=>window.lastIPC=s}});
    await page.route('**/*',r=>{
      const req=r.request(),url=req.url();
      assert(url.startsWith(base),url);
      const file=url.slice(base.length)||'index.html';
      calls.push(file);
      if(file==='session.json')return r.fulfill({json:{name}});
      if(file==='avatar.glb')return r.fulfill({contentType:'model/gltf-binary',body:glb});
      if(file==='snapshot.png') {
        snapshot=req.postDataBuffer();
        return r.fulfill({status:202,body:''});
      }
      const mime={'index.html':'text/html','studio.js':'application/javascript','studio.css':'text/css'}[file];
      assert(mime,file);
      return r.fulfill({contentType:mime+'; charset=utf-8',body:dist(file)});
    });
    const shot=label=>page.screenshot({path:path.join(out,label+'.png')});
    const click=selector=>page.locator(selector).click();
    await page.goto(base);
    await page.waitForFunction(()=>document.activeElement?.id==='choose');
    await shot('welcome');
    await click('#choose');
    assert.equal(await page.evaluate(()=>window.lastIPC),'open');
    await page.evaluate(()=>window.nyaStatus({kind:'error',note:'Ungültige Datei'}));
    assert.equal(await page.textContent('#file-status'),'Ungültige Datei');
    if(source){
      const buf=fs.readFileSync(source);
      assert.equal(buf.subarray(0,8).toString(),'NYATUBE\0');
      const end=28+buf.readUInt32LE(12);
      name=JSON.parse(buf.subarray(28,end)).name;
      glb=buf.subarray(end);
      assert.equal(glb.length,buf.readUInt32LE(16));
      await page.reload();
      await page.locator('#loading').waitFor({state:'hidden'});
      assert.equal(await page.textContent('#model-name'),name);
      assert.equal(await page.textContent('#joint-total'),'126 Knochen');
      await page.evaluate(()=>document.querySelector('[data-motion="pause"]').click());
      await shot('model');
      await click('[data-pose="wave"]');
      await page.waitForFunction(()=>document.querySelector('[data-pose="wave"]').getAttribute('aria-pressed')==='true');
      await shot('wave');
      await click('#tab-face');
      assert.equal(await page.getAttribute('[data-direction="down"]','aria-checked'),'true');
      assert.equal(await page.inputValue('#control-detail-strength'),'97');
      await click('#tab-rig');
      await page.selectOption('#bone','ear.tip.L');
      await click('#tab-body');
      await click('#camera');
      assert.equal(await page.textContent('#cam-status'),'Aus');
      await click('#cam-toggle');
      await page.waitForFunction(()=>document.querySelector('#cam-video').videoWidth>0);
      await shot('camera');
      await click('#cam-close');
      assert(await page.evaluate(()=>!document.querySelector('#cam-video').srcObject));
      await click('#save');
      for(let i=0;i<200&&!snapshot;i++)await page.waitForTimeout(100);
      assert(snapshot?.subarray(1,4).toString()==='PNG');
      assert.equal(Math.max(snapshot.readUInt32BE(16),snapshot.readUInt32BE(20)),2400);
      await page.keyboard.press('Control+o');
      assert.equal(await page.evaluate(()=>window.lastIPC),'open');
    }
    const report={engine:browser.version(),model:name,glb:glb?.length,png:snapshot?.length,calls,errors};
    fs.writeFileSync(path.join(out,'studio.json'),JSON.stringify(report,null,2));
    console.log(report);
    assert.deepEqual(errors,[]);
  }finally{await browser.close()}
})().catch(err=>{console.error(err);process.exitCode=1});
