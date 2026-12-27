const {chromium}=require('playwright');
(async()=>{const b=await chromium.launch();const p=await b.newPage({viewport:{width:1080,height:1920},deviceScaleFactor:1});
const errs=[];p.on('pageerror',e=>errs.push(e.message));p.on('console',m=>{if(m.type()==='error')errs.push(m.text())});
await p.goto('file://'+__dirname+'/video.html');await p.evaluate(()=>window.ready);
require('fs').mkdirSync(__dirname+'/stills',{recursive:true});
for(const t of process.argv.slice(2).map(Number)){await p.evaluate(t=>render(t),t);await p.screenshot({path:`${__dirname}/stills/s_${t.toFixed(2)}.png`});}
if(errs.length)console.log('ERR',errs.join('\n'));await b.close();})();
