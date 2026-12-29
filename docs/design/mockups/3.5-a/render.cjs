// Запуск из корня репозитория после npm ci в app. Только безоконный Chromium.
 const fs=require('node:fs')
 const path=require('node:path')
 const {createRequire}=require('node:module')
 const {chromium}=createRequire(path.resolve(__dirname,'../../../../app/package.json'))('playwright')
 const {model,page,scenes}=require('./scenes.cjs')
 const figure=require('./figure.cjs')
 const read=file=>fs.readFileSync(path.join(__dirname,file),'utf8')
 const family=fs.readFileSync(path.join(__dirname,'fonts/NotoSans-Regular.ttf')).toString('base64')
 const styling=`${read('../../tokens/tokens.css')}
 @font-face {font-family:"Noto Sans";src:url(data:font/ttf;base64,${family})}
 ${read('layout.css')}`
 const flags=process.argv.slice(2)
 const audit=flags.includes('--check'), demo=flags.includes('--demo')
 async function run(){
   const browser=await chromium.launch()
   let total=0,broken=0
   try{
     for(const scale of (audit?[1,1.5,2]:[1])){
       const tab=await browser.newPage({deviceScaleFactor:scale})
       for(const width of [1280,1920]){
         const wide=width===1920,height=wide?1080:640
         await tab.setViewportSize({width,height})
         for(const lang of ['ru','en'])for(const theme of ['light','dark','hc'])for(const scene of scenes)for(const mode of ['input','plot']){
           const name=[mode,scene,width,lang,theme].join('-')
           if(demo&&!(lang==='ru'&&theme==='light'&&!wide||lang==='en'&&theme==='dark'&&wide&&scene==='step'))continue
           const m=model(scene,lang)
           const content=page(m,mode==='input',wide)
           if(/undefined|NaN|\[object /.test(content))throw Error(name)
           await tab.setContent(`<!doctype html><html lang="${lang}" data-theme="${theme}"><meta charset="UTF-8"><style>${styling}</style>
             <body class="${mode} ${scene==='error'?'error-state':scene}">${content}</body></html>`)
           await tab.evaluate(async()=>{await document.fonts.load('14px "Noto Sans"');await document.fonts.ready})
           const chart=tab.locator('#chart'),box=await chart.boundingBox()
           const svg=figure(m,box.width,box.height,wide)
           await chart.evaluate((el,svg)=>el.append(document.importNode(new DOMParser().parseFromString(svg,'image/svg+xml').documentElement,true)),svg)
           const issues=await tab.evaluate(()=>{
             const problems=[]
             const elements=sel=>Array.from(document.querySelectorAll(sel))
             for(const el of elements('body,body *:not(svg *)')){
               if(el instanceof SVGElement)continue
               const r=el.getBoundingClientRect()
               if(r.right>innerWidth+1||r.bottom>innerHeight+1||r.left< -1||r.top< -1)problems.push('окно '+el.className)
               if(el.clientWidth&&el.scrollWidth>el.clientWidth+1)problems.push(`ширина ${el.className||el.tagName} +${el.scrollWidth-el.clientWidth}`)
               if(el.clientHeight&&el.scrollHeight>el.clientHeight+1)problems.push(`высота ${el.className||el.tagName} +${el.scrollHeight-el.clientHeight}`)
             }
             // Проверка текста макетов и размеров показанных команд.
             const lum=color=>{
               const [r,g,b]=color.match(/[\d.]+/g).map(v=>Number(v)/255)
                 .map(v=>v<=.04045?v/12.92:((v+.055)/1.055)**2.4)
               return .2126*r+.7152*g+.0722*b
             }
             for(const el of elements('body *:not(svg,svg *)')){
               if(!Array.from(el.childNodes).some(n=>n.nodeType===3&&n.textContent.trim()))continue
               const style=getComputedStyle(el)
               const size=parseFloat(style.fontSize)
               if(size<12)problems.push('кегль '+el.className)
               let target=el
               while(target.parentElement&&getComputedStyle(target).backgroundColor==='rgba(0, 0, 0, 0)')target=target.parentElement
               const fg=lum(style.color),bg=lum(getComputedStyle(target).backgroundColor)
               if((Math.max(fg,bg)+.05)/(Math.min(fg,bg)+.05)<(size>=24?3:4.5))problems.push('контраст '+el.className)
             }
             for(const el of elements('.cmd,nav span,.input,.choice,.all>div,tbody tr')){
               const b=el.getBoundingClientRect()
               if(b.width<24||b.height<24)problems.push('мишень '+el.className)
             }
             for(const el of elements('.scheme text,#chart text')){
               if(parseFloat(getComputedStyle(el).fontSize)*el.getScreenCTM().d<12)problems.push('кегль '+el.textContent)
             }
             const plot=document.querySelector('#chart').getBoundingClientRect()
             if(plot.height<200||document.querySelector('main').clientWidth<560)problems.push('малое поле')
             const labels=elements('#chart text')
             for(const [j,label] of labels.entries()){
               const a=label.getBoundingClientRect()
               if(a.left<plot.left||a.right>plot.right||a.bottom>plot.bottom||a.top<plot.top)problems.push('подпись '+label.textContent)
               for(const b of labels.slice(0,j).map(e=>e.getBoundingClientRect())){
                 if(a.left<b.right&&a.right>b.left&&a.top<b.bottom&&a.bottom>b.top)problems.push('пересечение '+label.textContent)
               }
             }
             return problems
           })
           if(issues.length){console.log(name,scale,issues.join('; '));broken++}
           if(!audit)await tab.screenshot({path:path.join(__dirname,'images',name+'.png')})
           total++
         }
       }
       await tab.close()
     }
   }finally{await browser.close()}
   console.log(`Кадров ${total}, с нарушениями ${broken}`)
   if(broken)process.exitCode=1
 }
 run().catch(e=>{console.error(e);process.exitCode=1})
