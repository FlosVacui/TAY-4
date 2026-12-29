// Сборка из записанных ответов. У ядра запрашивается только formatNumber.
const fs = require('node:fs')
const path = require('node:path')
const app = path.resolve(__dirname, '../../../../app')
const fromApp = require('node:module').createRequire(path.join(app, 'package.json'))
const json = name => JSON.parse(fs.readFileSync(path.join(app, name+'.json')))
const sample = id => json('contract/samples/uc-0'+id)
async function prepare(){
  const {createServer} = await import(require('node:url').pathToFileURL(fromApp.resolve('vite')))
  const vite = await createServer({root:app,configFile:false,server:{middlewareMode:true,watch:null,hmr:false}})
  try {
    const {WasmCore}=await vite.ssrLoadModule('/contract/wasm.ts')
    const {Dictionary}=await vite.ssrLoadModule('/i18n/index.ts')
    const {Words}=await vite.ssrLoadModule('/view/words.ts')
    const {typeInfo}=await vite.ssrLoadModule('/view/elements.ts')
    const core=new WasmCore(await WebAssembly.compile(fs.readFileSync(path.join(app,'contract/tay4.wasm'))))
    const langs=['ru','en']
    const words=langs.map(lang=>new Words(new Dictionary(lang),core))
    const pair = fn=>words.map(fn)
    const value = v=>pair(w=>{
      const text=w.numbers([v])[0]
      if(text===null) throw Error(JSON.stringify(v))
      return text+w.unit(v.unit)
    })
    const tables=r=>r.tables.map(t=>({
      kind:t.kind,heads:t.columns.map(c=>pair(w=>w.t('q.'+c.quantity)+w.unit(c.unit))),
      rows:t.rows.map(row=>row.cells.map(c=>c.value?.format ? value({...c.value,unit:'none'}) : ['Не применяется','Not applicable']))
    }))
    function collect(a){
      const r=a.result,d=r.diagrams[0],curve=d?.curves[0]
      const metrics=Object.fromEntries(r.indicators.flatMap(g=>g.items.map(j=>[j.id,j.value?value(j.value):{reason:j.reason?.reason}])))
      const marks=d?.marks.map(m=>({kind:m.kind,x:m.x,y:m.y,label:m.value&&value(m.value.value)}))
      return {metrics,tables:tables(r),marks,guides:d?.guides,
        x:curve&&a.columns[curve.x],y:curve&&a.columns[curve.y]}
    }
    const variants=[]
    for(const id of [4,5]){
      const s=sample(id)
      // У последнего K есть ответы для двух полос. Сравниваем одну и ту же полосу ±5 %.
      const processes=s.answers.filter(a=>a.study.kind==='process'&&a.study.band==='five')
      // Минимум перебирает всю сетку A. В UC-05 один общий ответ для этого диапазона.
      const grid=s.answers.find(x=>x.study.kind==='minimum')
      for(const a of processes){
        const A=a.letters.A
        const variant={id,A}
        for(const k of ['summary','nyquist','process','rootTable','freqTable','poleZero','hurwitz','routhGrid','minimum','magnitude']){
          const item=k==='process'?a:k==='minimum'?grid:s.answers.find(x=>x.study.kind===k&&x.letters.A===A&&(id!==4||k!=='nyquist'||x.study.marks))
          if(item)variant[k]=k==='summary'?item.result.summary:k==='magnitude'?{metrics:collect(item).metrics}:collect(item)
        }
        variants.push(variant)
      }
    }
    const critical=sample('3b').answers.find(a=>a.study.kind==='rootLocusK'&&a.result.indicators.length)
    const links={}
    for(const id of [4,5,8])links[id]=sample(id).system.elements.map(e=>({...e,values:e.params,...typeInfo(e.position,e.type)}))
    const dict=langs.map(lang=>Object.fromEntries(Object.entries(json('i18n/'+lang))
       .filter(([k])=>k!=='cmd.keepInView'&&/^(cmd|menu|view|tab|ind|link|nonlinear|signal|par|state|unit|status|pos)\./.test(k))))
    const data={variants,links,dict,critical:{A:critical.letters.A,metrics:collect(critical).metrics}}
    const out='const DATA='+JSON.stringify(data)+'\n'
    const file=path.join(__dirname,'samples.js')
    if(process.argv.includes('--check')) require('node:assert/strict').equal(fs.readFileSync(file,'utf8')===out,true,'Обновите samples.js')
    else fs.writeFileSync(file,out)
    console.log(variants.length,'вариантов,',out.length,'знаков')
  }finally{await vite.close()}
}
prepare().catch(e=>{console.error(e);process.exitCode=1})
