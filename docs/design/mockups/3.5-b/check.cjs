// Из каталога 3.5-b. По умолчанию пишет только 14 ключевых кадров.
const fs=require('node:fs')
const path=require('node:path')
const {pathToFileURL}=require('node:url')
const assert=require('node:assert/strict')
const {chromium}=require('../../../../app/node_modules/playwright')
const dir=path.resolve(__dirname,'../../../../.scratch/b')
const images=path.join(__dirname,'images')
const file=pathToFileURL(path.resolve(process.env.PROTOTYPE||path.join(__dirname,'index.html'))).href
const complete=process.argv.includes('--all')
const capture=process.argv.includes('--write')
const data=require('node:vm').runInNewContext(fs.readFileSync(path.join(__dirname,'samples.js'),'utf8')+'\nDATA')
const errors=[]
async function check(){
 fs.mkdirSync(dir,{recursive:true})
 fs.mkdirSync(images,{recursive:true})
 const browser=await chromium.launch()
 try{
  const p=await browser.newPage()
  p.setDefaultTimeout(3000)
  p.on('pageerror',e=>errors.push(e.message))
  const open=(scene='default',lang='ru',theme='light')=>p.goto(file+`?scene=${scene}&lang=${lang}&theme=${theme}`)
  const click=a=>p.locator(`[data-act="${a}"]:visible`).last().click()
  const key=k=>p.keyboard.press(k)
  const size=(width=1280,height=640)=>p.setViewportSize({width,height})
  const shot=async(name)=>{if(capture)await p.screenshot({path:path.join(images,name+'.png')})}
  const enter=async v=>{await p.keyboard.type(v);await key('Enter')}
  const checkSelected=async id=>{
    assert.equal(await p.locator('.selected .sample').getAttribute('data-act'),'select:'+id)
    assert.equal(await p.locator('.chosen').getAttribute('data-act'),'select:'+id)
    assert.equal(await p.locator('.chosen .trace').getAttribute('class'),await p.locator('.selected .trace').getAttribute('class'))
  }
  await require('./review.cjs')({p,open,click,key,size,shot})
  await size()
  for(const [scene,id] of [['delay',4],['gain',5]]){
    await open(scene)
    await p.locator('#A').focus()
    for(const v of data.variants.filter(v=>v.id===id)){
      await enter(v.A.replace('.',','))
      assert.equal(await p.inputValue('#A'),v.A.replace('.',','))
      assert.equal(await p.evaluate(()=>document.activeElement.selectionStart),0)
      const group=id===4?v.nyquist:v.process
      for(const [metric,m] of Object.entries(group.metrics)){
        const cell=p.locator('.metrics [data-metric="'+metric+'"]')
        if(await cell.count())assert.equal(await cell.textContent(),m[0])
      }
      assert.equal(await p.locator('.chosen polyline.trace').evaluate(e=>e.points.length),group.x.length)
    }
  }
  await enter('-1');await enter('2')
  assert.equal(await p.inputValue('#A'),'2')
  await enter('4.0740');await enter('1')
  assert.equal(await p.inputValue('#A'),'1')
  await enter('1x')
  assert.equal(await p.locator('[role=alert]').count(),1)
  assert.deepEqual(await p.locator('#A').evaluate(el=>[el.selectionStart,el.selectionEnd]),[1,2])
  await key('Control+a');await enter('2.03698')
  assert.equal(await p.locator('[role=alert]').count(),0)
  await click('hold')
  await p.locator('#slider').focus()
  await key('ArrowRight')
  assert.equal(await p.inputValue('#A'),'2,54622')
  await click('select:7');await checkSelected('7')
  await key('ArrowUp');await checkSelected('now')
  // На 1,7 с линии уже разошлись. Номер узла зависит от шага записи процесса.
  const node=data.variants[7].process.x.findIndex(t=>t>=1.7)
  const hit=await p.locator('.series:not(.chosen) .trace').evaluate((el,node)=>{
    const pt=el.points[node],box=el.ownerSVGElement.getBoundingClientRect()
    return [box.x+pt.x,box.y+pt.y]
  },node)
  await p.mouse.click(...hit);await checkSelected('7')
  assert.equal(await p.locator('#notifications>div').count(),0)
  await click('actions:7');await click('drop:7')
  assert.equal(await p.locator('.series').count(),1)
  await click('prop:W')
  const widths=await p.locator('dialog .param input').evaluateAll(nodes=>nodes.map(el=>el.clientWidth))
  assert.equal(new Set(widths).size,1)
  await key('Escape')
  assert.equal(await p.evaluate(()=>document.activeElement.dataset.act),'prop:W')
  await key('Control+4')
  await key('Control+PageDown')
  assert.ok((await p.locator('.title').innerText()).includes('ЛАЧХ'))
  await key('Control+PageUp')
  assert.equal(await p.locator('.canvas').count(),1)
  await key('Control+Tab')
  assert.equal(await p.locator('nav [aria-pressed=true]').getAttribute('data-act'),'tab:process')
  await key('Control+7');await click('views')
  assert.equal(await p.locator('dialog .list button').count(),12)
  await shot('analysis')
  await click('view:rootLocusK')
  assert.equal(await p.locator('main [data-metric=criticalGain]').textContent(),data.critical.metrics.criticalGain[0])
  for(const [tab,k] of [['roots','rootTable'],['routh','routhGrid'],['freq','freqTable'],['minimum','minimum']]){
    await click('tab:'+tab)
    if(tab==='freq'){await click('views');await click('view:freqTable')}
    const expected=data.variants[8][k].tables.flatMap(t=>t.rows.flatMap(row=>row.map(c=>c[0])))
    assert.deepEqual(await p.locator('main td').allTextContents(),Array.from(expected))
  }
  await click('side');await click('beside:routh');await shot('tables')
  assert.equal(await p.locator('article').count(),2)
  await open('delay')
  await p.locator('#A').fill('0,351')
  await p.locator('header [data-act="hold"]').click()
  assert.equal(await p.locator('.sample[data-act="select:2"]').count(),1)
  await p.locator('#A').fill('0,5265')
  await key('Control+Shift+P')
  assert.equal(await p.locator('.sample[data-act="select:3"]').count(),1)
  await open('fix')
  await p.locator('#D').focus();await enter('x')
  await p.locator('#A').focus();await enter('0,1755')
  assert.ok((await p.locator('[role=alert]').innerText()).includes('D'))
  await p.locator('#D').focus();await enter('0')
  await p.locator('#A').focus();await enter('0,1755')
  const [download]=await Promise.all([p.waitForEvent('download'),click('export')])
  const text=fs.readFileSync(await download.path(),'utf8')
  assert.equal(await p.evaluate(s=>new DOMParser().parseFromString(s,'image/svg+xml').querySelectorAll('parsererror').length,text),0)
  assert.ok(text.includes('Текущий')&&text.includes('ω₁₈₀'))
  await click('scenes');await click('scene:gain')
  assert.equal(await p.locator('dialog [data-act^=discard]').count(),1)
  await click('discard:scene:gain')
  await click('states');await click('state:empty');await click('recalc')
  await p.waitForFunction(()=>document.querySelector('progress')?.value>0)
  if(complete)await p.screenshot({path:path.join(dir,'progress.png')})
  await click('states');const paused=await p.locator('progress').getAttribute('value')
  await p.waitForTimeout(500)
  assert.equal(await p.locator('progress').getAttribute('value'),paused);await key('Escape')
  await key('Shift+Escape')
  assert.equal(await p.locator('main .partial').count(),1)
  await click('resume')
  assert.equal(await p.locator('progress').count(),1)
  await open('nine');await shot('nine')
  await click('left')
  assert.equal(await p.locator('nav span').first().isVisible(),false)
  await click('left')
  await p.locator('footer [data-act=right]').click()
  assert.ok(await p.locator('#A').isVisible())
  await p.locator('footer [data-act=right]').click()
  assert.equal(await p.locator('.series').count(),9)
  const sticky=async()=>p.locator('.now').evaluate(el=>el.getBoundingClientRect().y)
  const start=await sticky()
  await p.locator('.scroll').evaluate(el=>el.scrollTop=1000)
  assert.equal(await sticky(),start)
  await p.locator('#A').focus();await enter('0.4')
  assert.equal(await p.locator('.old').count(),1)
  assert.equal(await p.locator('.row:not(.now) .old').count(),0)
  if(complete)await p.screenshot({path:path.join(dir,'stale.png')})
  await open();await click('prop:W');if(complete)await p.screenshot({path:path.join(dir,'properties.png')});await key('Escape')
  for(const id of ['nonlinear','swap','compat']){
    await click('options');await click(id)
    assert.equal(await p.locator('.now small').innerText(),'Текущий · Устарело')
    if(id==='nonlinear'){
      await p.locator('.block.N').click()
      assert.equal(await p.locator('dialog .param').count(),4)
      await key('Escape')
    }
    await click('options');await click(id)
  }
  await click('openLoop');await click('loop:x')
  assert.equal(await p.locator('.now small').innerText(),'Текущий · Устарело')
  await click('options');await click('lock')
  assert.equal(await p.locator('#A').isEditable(),false)
  await open();await click('options');await click('mac');await click('menu:file');if(complete)await p.screenshot({path:path.join(dir,'mac.png')})
  await open();await p.emulateMedia({forcedColors:'active'})
  await p.locator('header .primary').focus()
  assert.equal(await p.locator('header .primary').evaluate(el=>getComputedStyle(el).color!==getComputedStyle(el).backgroundColor),true)
  await shot('forced')
  await p.emulateMedia({forcedColors:'none'})
  console.log('Ввод 12/12, 4 таблицы, выбор, закрепление, фокус, состояния и SVG прошли')
  let count=0,labels=0
  for(const [width,height] of [[1280,640],[1920,1080]]){
   for(const zoom of [1,1.5,2]){
    await size(Math.floor(width/zoom),Math.floor(height/zoom))
    for(const scene of ['default','compare'])for(const theme of ['light','dark','hc'])for(const lang of ['ru','en']){
     await open(scene,lang,theme)
     const name=[scene,width,zoom,theme,lang].join('-')
     const issues=await p.evaluate(()=>{
       const issues=[]
       const lines=[...document.querySelectorAll('.series')]
       const list=[...document.querySelectorAll('.sample')]
       if(lines.length!==list.length||document.querySelectorAll('nav button').length!==7)issues.push('неполный набор')
       for(const row of list){
         const curve=lines.find(g=>g.dataset.act===row.dataset.act)
         if(!curve||curve.querySelector('.trace').getAttribute('class')!==row.querySelector('.trace').getAttribute('class'))issues.push('линия')
         if(curve?.querySelector('.symbol')?.innerHTML!==row.querySelector('.symbol').innerHTML)issues.push('знак')
       }
       if(!document.querySelector('.note'))issues.push('нет подписи')
       const screen=e=>e.getBoundingClientRect()
       if(document.body.scrollWidth>innerWidth||document.body.scrollHeight>innerHeight)issues.push('окно')
       if(!document.querySelector('.canvas svg'))issues.push('нет поля')
       for(const el of document.querySelectorAll('button,input')){
         const b=screen(el)
         if(!b.width||!b.height)continue
         if(b.width<23.99||b.height<23.99)issues.push('мишень '+el.outerHTML.slice(0,72))
         if(el.scrollWidth>el.clientWidth+1&&el.tagName==='BUTTON')issues.push('обрезка '+el.dataset.act)
       }
       const A=screen(document.querySelector('#A'))
       if(!A.width||A.bottom>innerHeight||A.right>innerWidth)issues.push('поле A')
       for(const node of document.querySelectorAll('.note')){
         const b=node.getBBox()
         for(const line of document.querySelectorAll('.series .trace')){
           const pts=line.points
           for(let i=1;i<pts.length;i++){
             const a=pts[i-1],c=pts[i]
             if(Math.min(a.x,c.x)<b.x+b.width&&Math.max(a.x,c.x)>b.x&&Math.min(a.y,c.y)<b.y+b.height&&Math.max(a.y,c.y)>b.y){
               issues.push('текст на линии '+node.textContent);break
             }
           }
         }
       }
       for(const line of document.querySelectorAll('.leader'))if(line.getTotalLength()>96)issues.push('длина выноски')
       return issues
     })
     if(issues.length)errors.push(name+' '+issues.join(', '))
     const caseId=scene==='compare'?7:1
     const chart=scene==='compare'?'process':'nyquist'
     const langIndex=lang==='ru'?0:1
     const chartData=data.variants[caseId][chart]
     const labelsOnChart=await p.locator('.note').allTextContents()
     const expectedLabels=chart==='nyquist'?['γ = '+chartData.metrics.phaseMargin[langIndex],'ω₁₈₀']:
       ['yₘₐₓ = '+chartData.metrics.maximum[langIndex],(langIndex?'tₛ':'tₚ')+' = '+chartData.metrics.settlingTime[langIndex]]
     assert.deepEqual(labelsOnChart,expectedLabels,name)
     const indices=chart==='nyquist'?[1,0,2,3,4]:[7,5,6,8,9,10,11]
     for(const [j,row] of (await p.locator('.row .sample').all()).entries()){
       const v=data.variants[indices[j]]
       assert.ok((await row.innerText()).includes(v.A.replace('.',langIndex?'.':',')))
       for(const cell of await row.locator('[data-metric]').all()){
         const metric=await cell.getAttribute('data-metric')
         assert.equal(await cell.textContent(),v[chart].metrics[metric][langIndex])
       }
     }
     labels+=await p.locator('.note').count()
     const expected=data.variants[scene==='compare'?7:1][scene==='compare'?'process':'nyquist'].metrics
     for(const el of await p.locator('.metrics strong').all()){
       assert.equal(await el.textContent(),expected[await el.getAttribute('data-metric')][lang==='ru'?0:1])
     }
     if(complete)await p.screenshot({path:path.join(dir,name+'.png')})
     if(zoom===1&&((width===1280&&scene==='default'&&lang==='ru')||(width===1920&&scene==='compare'&&lang==='en')))await shot(name)
     if(width===1280&&zoom===2){
       await click('right')
       assert.ok(await p.locator('.scroll').evaluate(el=>el.clientHeight>=90))
       if(scene==='compare'&&lang==='ru'&&theme==='dark')await shot('zoom')
     }
     count++
    }
   }
  }
  console.log(count,'окон,',labels,'подписей, замечаний',errors.length)
  if(errors.length){console.error(errors.slice(0,8));process.exitCode=1}
 }finally{await browser.close()}
}
check().catch(e=>{console.error(e);process.exitCode=1})
