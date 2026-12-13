// Run with Node and Playwright. Set BROWSER_CHANNEL=msedge for installed Edge.
const assert = require('node:assert/strict');
const path = require('node:path');
const {pathToFileURL} = require('node:url');
const {chromium} = require('playwright');
(async () => {
  const browser = await chromium.launch({channel: process.env.BROWSER_CHANNEL});
  try {
    const html = path.resolve(__dirname, '../companion/phone-theremin.html');
    const receiver = await browser.newPage({viewport:{width:1200,height:920}});
    const sender = await browser.newPage({viewport:{width:390,height:844},hasTouch:true});
    const errors = [];
    for(const page of [sender,receiver]){
      page.on('pageerror', e=>errors.push(e));
      page.setDefaultTimeout(12000);
    }
    const url='https://fantuz.github.io/OpenTheremin-Bridge/';
    await sender.route(url, r=>r.fulfill({path:html,contentType:'text/html'}));
    await receiver.goto(pathToFileURL(html).href);
    await sender.goto(url);
    for(const page of [sender,receiver]) {
      await page.click('#wireless summary');
      assert(await page.evaluate(()=>document.body.scrollWidth<=innerWidth));
    }
    async function pair(){
      await receiver.click('#receive');
      await sender.click('#send');
      await receiver.waitForSelector('#localCode');
      await sender.fill('#remoteCode', 'invalid');
      await sender.click('#pair');
      assert.match(await sender.textContent('#peerStatus'),/Invalid code/);
      await sender.fill('#remoteCode', await receiver.inputValue('#localCode'));
      await sender.click('#pair');
      await sender.waitForSelector('#localCode');
      await receiver.fill('#remoteCode',await sender.inputValue('#localCode'));
      await receiver.click('#pair');
      await receiver.waitForFunction(()=>peer?.channel.readyState==='open');
      await sender.waitForFunction(()=>peer?.channel.readyState==='open');
    }
    await pair();
    await receiver.evaluate(()=>{window.sent=[];output={send:m=>sent.push(m)}});
    await sender.keyboard.down('a');
    await receiver.waitForFunction(()=>owner==='phone'&&Math.abs(note-60)<.01);
    assert.deepEqual(await receiver.evaluate(()=>sent.slice(-2)),[[177,18,42],[177,7,95]]);
    await sender.keyboard.up('a');
    await receiver.waitForFunction(()=>!playing);
    await sender.click('#tilt');
    // The motion permission prompt can finish after the click. Send the
    // one simulated calibration sample only once the listener is installed.
    await sender.waitForFunction(()=>tiltSession?.listening);
    await sender.evaluate(()=>{window.motion=(x,y,z)=>dispatchEvent(new DeviceMotionEvent('devicemotion',{accelerationIncludingGravity:{x,y,z}}));motion(0,0,9.81)});
    await sender.waitForFunction(()=>tiltSession?.ready);
    await sender.evaluate(()=>motion(-3,2,9));
    await receiver.waitForFunction(()=>owner==='phone'&&note>74&&level>.62);
    assert(await sender.evaluate(()=>document.body.scrollWidth<=innerWidth));
    await sender.evaluate(()=>clearInterval(peer.clock));
    await receiver.waitForFunction(()=>!playing);
    assert.deepEqual(await receiver.evaluate(()=>sent.at(-1)),[177,7,0]);
    await sender.evaluate(()=>peer.channel.send(Uint8Array.of(0,0,127)));
    await receiver.waitForFunction(()=>playing);
    await sender.evaluate(()=>peer.channel.send(Uint8Array.of(255,0,127)));
    await receiver.waitForFunction(()=>!peer&&!playing);
    assert.deepEqual(await receiver.evaluate(()=>sent.at(-1)),[177,7,0]);
    await sender.waitForFunction(()=>!peer);
    await sender.click('#tilt');
    // Taking local control while the phone is playing must retain pointer-up.
    for(const selector of ['#pad','#keys .ivory']){
      await pair();
      await sender.keyboard.down('a');
      await receiver.waitForFunction(()=>owner==='phone');
      await receiver.click(selector);
      await sender.keyboard.up('a');
      assert.deepEqual(await receiver.evaluate(()=>[!!peer,playing,pointer,sent.at(-1)]),
        [false,false,null,[177,7,0]],'local release after phone takeover: '+selector);
      await sender.waitForFunction(()=>!peer);
    }

    // Stop must also cancel a serial selection or open that finishes later.
    await receiver.evaluate(()=>{
      window.fakePort={opened:0,closed:0,
        async open(options){
          this.opened++;
          window.baud=options.baudRate;
          await new Promise(resolve=>{window.finishOpen=resolve});
        },
        async close(){this.closed++},
        get readable(){throw Error('late port must never start reading')}
      };
      Object.defineProperty(navigator,'serial',{value:{
        requestPort:()=>new Promise(resolve=>{window.choose=()=>resolve(fakePort)})
      },configurable:true});
      window.pending=serial.onclick();
    });
    await receiver.evaluate(async()=>{stop();choose();await pending});
    assert.equal(await receiver.evaluate(()=>fakePort.opened),0);
    await receiver.evaluate(()=>{window.pending=serial.onclick();choose()});
    await receiver.waitForFunction(()=>!!window.finishOpen);
    await receiver.evaluate(async()=>{stop();finishOpen();await pending});
    assert.deepEqual(await receiver.evaluate(()=>[baud,fakePort.closed,!!reader,serial.disabled]),
      [31250,1,false,false]);

    // Feed fragmented controller messages with running status and MIDI clock.
    await receiver.evaluate(()=>{
      window.sent=[];
      const parse=parser();
      parse([0xb0,7,3,0xb1,18]);parse([64,7,0xf8,90]);parse([123,0]);
    });
    assert.deepEqual(await receiver.evaluate(()=>sent.slice(-3)),[[177,18,64],[177,7,90],[177,7,0]]);
    assert.deepEqual(errors,[]);
    console.log('WebRTC pairing, key and tilt controls, MIDI mapping, watchdog and invalid-frame shutdown passed.');
  } finally {await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
