const {chromium}=require('playwright');const {spawn}=require('child_process');
(async()=>{const FPS=30,DUR=22,NF=FPS*DUR;fs=require('fs');fs.mkdirSync(__dirname+'/frames',{recursive:true});
const b=await chromium.launch();const p=await b.newPage({viewport:{width:1920,height:1080},deviceScaleFactor:1});
const errs=[];p.on('pageerror',e=>errs.push(e.message));
await p.goto('file://'+__dirname+'/video.html');await p.evaluate(()=>window.ready);
for(let i=0;i<NF;i++){await p.evaluate(t=>render(t),i/FPS);await p.screenshot({path:`${__dirname}/frames/f${String(i).padStart(4,'0')}.png`});if(i%60==0)console.log(i);}
console.log('errors:',errs.length?errs:'none');await b.close();})();
