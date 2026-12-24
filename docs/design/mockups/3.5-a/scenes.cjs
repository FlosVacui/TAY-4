// Набор статичных кадров. Здесь нет рабочих обработчиков команд или расчёта.
 const {icon,scheme,keyLine}=require('./art.cjs')
 const app='../../../../app/'
 const dictionary={ru:require(app+'i18n/ru.json'),en:require(app+'i18n/en.json')}
 const samples=[4,5].map(i=>require(app+`contract/samples/uc-0${i}.json`).answers)
 const scenes=['nyquist','step','analysis','long','error','stale']
 const tabs=['system','roots','routh','freq','process','minimum','analysis']
 const views=['poleZero','rootLocusK','nichols','describingFunction','harmonic','phasePortrait','dPartition2','dPartition1','closedBode','sensitivity','weight','stepByRoots']

 // Подписи из контрольных таблиц и стенда. Последовательность строк по A.
 const nyquist=[
   ['0','34.7°','8.0','2.6801'],
   ['0.1755','17.9°','2.9','2.0198'],
   ['0.351','1.1°','0.1','1.6877'],
   ['0.5265','−15.7°','−1.7','1.4733'],
   ['0.702','−32.5°','−3.1','1.3186']
 ]
 const processRows=[
   ['1.01849','10.112','4.1156','0.50458'],
   ['1.52773','17.391','3.7880','0.60439'],
   ['2.03698','24.206','4.9975','0.67073'],
   ['3.05547','36.255','6.0353','0.75342'],
   ['4.07396','46.531','7.1383','0.80292']
 ]
 function model(scene,lang){
   const step=scene==='step', analysis=scene==='analysis', freq=!step&&!analysis
   const kind=step?'process':analysis?'poleZero':'nyquist'
   const records=samples[freq?0:1].filter(a=>a.study.kind===kind && (!freq || a.study.marks))
   const rows=freq?nyquist:processRows
   const selected=freq?1:2
   const color=freq?[1,0,2,3,4]:[1,2,0,3,4]
   const answers=rows.map(([a])=>records.find(x=>x.letters.A===a))
   if(answers.some(a=>!a))throw Error('Не найден образец')
   const t=(ru,en)=>en===undefined?dictionary[lang][ru]:(lang==='ru'?ru:en)
   const n=str=>lang==='ru'?str.replaceAll('.',','):str
   return {scene,lang,t,n,step,freq,analysis,kind,rows,selected,color,answers}
 }

 function page(m,dense,wide){
   const {scene,t,n,freq,step,analysis,selected,rows,color}=m
   const stale=scene==='stale', bad=scene==='error', long=scene==='long'
   const sec=t('с','s'), db=t('дБ','dB'), rad=t('рад/с','rad/s')
   const value=n(rows[selected][0])
   const file=long?t('Контур регулирования температуры теплообменника · Запаздывание.json','Heat exchanger temperature control loop · Transport delay.json'):
     freq?t('Контур с запаздыванием.json','Loop with delay.json'):t('Регулятор скорости.json','Speed controller.json')
   const selectedTab=freq?'freq':step?'process':'analysis'
   const title=freq?t('Годограф Найквиста','Nyquist plot'):step?t('Переходный процесс','Step response'):t('view.poleZero')
   const cmd=(key,label='',cls='')=>`<span class="cmd ${cls}">${icon(key)}${label}</span>`
   const sep='<i class="sep"></i>', spring='<i class="spring"></i>'
   const brand=`<b class="brand">${icon('logo')}${t('ТАУ-4','TAU-4')}</b>`
   const menus=t('Файл|Правка|Схема|Исследование|Анализ|Расчёт|Вид|Справка','File|Edit|Diagram|Study|Analysis|Calculation|View|Help').split('|').map(s=>`<span>${s}</span>`).join('')
   const filename=`<span class="filename">${icon('file')}${file}</span>`
   const run=cmd('run',t('Пересчитать','Recalculate')+'<kbd>F9</kbd>','primary')
   const actions=cmd('pin',t('Закрепить','Pin curves'))+cmd('export',t('Экспорт','Export'))
   const present=cmd('screen',t('Презентация','Present'))
   const nav=`<nav>${tabs.map(id=>`<span class="${id===selectedTab?'active':''}">${dense?'':icon(id)}${t('tab.'+id)}${stale&&id===selectedTab?icon('clock'):''}</span>`).join('')}</nav>`
   const header=dense?
     `<header>${brand}${sep}${menus}${spring}${filename}</header>
      <section class="toolbar">${cmd('open',t('Открыть','Open'))}${cmd('save',t('Сохранить','Save'))}${sep}${cmd('back')}${cmd('back','','flip')}${sep}${run}${actions}${spring}${present}${sep}${cmd('tune')}</section>`:
     `<header>${cmd('menu')}${brand}${sep}${filename}${spring}${cmd('save')}${cmd('back')}${sep}${actions}${cmd('screen')}${run}</header>`
   const heading=(name,after='')=>`<h2>${name}${spring}${after}</h2>`
   const diagram=`<section class="diagram">${heading(t('Схема системы','System diagram'),cmd('panel'))}${scheme()}</section>`
   const inputA=bad?n('0.17x'):stale?n('0.351'):value
   const error=bad?`<div class="error">${icon('warning')}${t('Недопустимый знак «x». Введите число.','Invalid character “x”. Enter a number.')}</div>`:''
   const entry=`<div class="entry"><b>A</b><span>${freq?t('Запаздывание','Delay'):t('Усиление','Gain')} · W</span>${spring}<strong class="input ${bad?'wrong':'focus'}">${inputA}</strong><span>${freq?sec:''}</span>${cmd('tune')}</div>${error}`
   const names=[t('Коэффициент усиления','Gain'),t('Запаздывание','Transport delay'),t('Постоянная времени','Time constant'),t('Постоянная времени','Time constant')]
   const params=['K','τ','T₁','T₂'].map((k,i)=>`<div class="param"><b>${k}</b><span>${names[i]}</span><span class="input">${n([freq?'1':'A',freq?'A':'0','0.73','0.37'][i])}</span><span>${i?sec:''}</span></div>`).join('')
   const formula='<div class="formula"><i>W(p) = </i><span class="fraction"><em>K</em><em>(T₁ p + 1)(T₂ p + 1)</em></span><i>e<sup>−τp</sup></i></div>'
   const type=t('Второго порядка с запаздыванием','Second order with transport delay')
   const details=`<section class="details">${heading(t('Объект управления W','Plant W'),cmd('up'))}
     <div class="choice">${type}${spring}${icon('down')}</div>${formula}${params}
     ${wide?`<div class="extra">${heading(t('Регулятор R','Controller R'))}
     ${freq?`<div class="param"><b>K</b><span>${names[0]}</span><span class="input">${n('4.07396')}</span></div>`:''}
     <div class="param"><b>T</b><span>${names[2]}</span><span class="input">${n('1.17')}</span>${sec}</div></div>`:''}
     </section>`
   const left=`<aside>${diagram}${details}<section class="values">${heading(t('Значения','Values'))}${entry}</section></aside>`
   const metric=(label,v)=>`<div><span>${label}</span><strong>${v}</strong></div>`
   const metrics=`<div class="metrics">${freq?
     metric(t('Запас по фазе','Phase margin'),n('17.9°'))+metric(t('Запас по модулю','Gain margin'),n('2.9')+' '+db):
     step?metric(t('Перерегулирование','Overshoot'),n('24.206')+' %')+metric(t('Время регулирования','Settling time'),n('4.9975')+' '+sec):
     metric(t('Устойчивость η','Stability degree η'),n('0.62073'))+metric(t('Колебательность μ','Oscillation μ'),n('2.4014'))}</div>`
   const facts=freq?[
     [t('Частота среза','Gain crossover'),n('1.6714')+' '+rad],
     [t('Частота при фазе −180°','Phase crossover'),n('2.0198')+' '+rad]]:
     step?[[t('Установившееся значение','Steady-state value'),n('0.67073')],[t('Время первого максимума','Peak time'),n('2.4114')+' '+sec]]:
     [[t('Степень затухания за период','Damping per period'),n('0.92694')]]
   const report=`<div class="facts">${facts.map(([k,v])=>`<div>${k}${spring}<b>${v}</b></div>`).join('')}</div>`
   const badge=`<span class="badge">${keyLine(0)}A = ${value}</span>`
   const status=bad?`<span class="invalid">${icon("warning")}${t("Ошибка ввода","Input error")}</span>`:`<span class="${stale?'old':'good'}">${icon(stale?'clock':'ok')}${stale?t('Устарело','Outdated'):t('Готово','Ready')}</span>`
   const columns=freq?[`τ, ${sec}`,'γ',`Gₘ, ${db}`,`ω₁₈₀`]:['K','σ, %',`${t("tₚ","tₛ")}, ${sec}`,'y∞']
   const extraCol=!dense||wide
   const stable=[t('Да','Yes'),t('Да','Yes'),t('Да','Yes'),t('Нет','No'),t('Нет','No')]
   const epsilon=['49.542','39.561','32.927','24.658','19.708']
   const table=`<section class="compare">${heading(stale?t("Сравнение · устарело","Comparison · outdated"):t('Сравнение','Comparison'),`<span class="count">${icon('pin')} 5</span>`)}
   <table><thead><tr>${columns.map((c,i)=>`<th>${c}</th>`).join('')}${extraCol?`<th>${freq?t("Уст.","Stable"):"ε, %"}</th>`:""}</tr></thead>
   <tbody>${rows.map((row,i)=>`<tr class="${i===selected?'chosen':''}">${row.map((v,j)=>`<td>${!j?keyLine(color[i]):''}${n(v)}</td>`).join('')}${extraCol?`<td>${freq?stable[i]:n(epsilon[i])}</td>`:""}</tr>`).join('')}</tbody></table>
   <div class="note">${freq?t('ω₁₈₀ — частота при фазе −180°, рад/с','ω₁₈₀ — phase crossover, rad/s'):t('tₚ — вход в полосу ±5 %','tₛ — settling within ±5%')}</div></section>`
   const allViews=`<section class="all">${heading(t('Виды анализа','Analysis views'),'<b>12</b>')}
     ${views.map((v,i)=>`<div class="${i?'':'chosen'}">${t('view.'+v)}${spring}${i?'':icon('tick')}</div>`).join('')}</section>`
   const compact=`${diagram}<section class="compact">${heading(t('Объект управления W','Plant W'),cmd('next'))}${wide&&!analysis?formula:''}${entry}</section>`
   const results=`<section class="results ${stale?'outdated':''}">${dense||wide?heading(stale?t("Показатели · устарели","Outdated results"):t('Показатели','Performance'),analysis?'':badge):''}${metrics}${dense||wide?report:''}</section>`
   const moreSettings=wide&&dense&&!analysis?`<section class="more-settings">${heading(freq?t('Отметки частоты','Frequency marks'):t('Настройки процесса','Response settings'),icon('tune'))}
     ${(freq?[[t('Начальная частота','Start frequency'),'0.27857',rad],[t('Конечная частота','End frequency'),'1.6714',rad],[t('Шаг по частоте','Frequency step'),'0.27857',rad]]:[[t('Начало интервала','Start time'),'0',sec],[t('Конец интервала','End time'),'12',sec],[t('Полоса допуска','Tolerance band'),'5','%']]).map(([k,v,u])=>`<div class="setting">${k}<span class="input">${n(v)}</span>${u}</div>`).join('')}</section>`:''
   const right=`<aside class="right">${dense?'':compact}${analysis?(dense||wide?results:'')+allViews:results+table}
     ${moreSettings}${(dense||wide)&&!analysis?`<div class="tail">${icon('layers')}${t('Сравнить в таблице','Open comparison table')}${spring}${icon('next')}</div>`:''}</aside>`
   const tools=cmd('pointer','','mode')+cmd('zoom')+cmd('fit')+sep+cmd('grid')+cmd('tune')
   const fast=`ω <span class="mini">${n('0.27857')}</span>–<span class="mini">${n('1.6714')}</span>${t('шаг','step')}<span class="mini">${n('0.27857')}</span>`
   const controls=dense&&!wide&&freq?`${t('Размыкание','Open loop')} <b>h</b>${icon('down')}${sep}${fast}${rad}`:freq?`${t('Размыкание','Open loop')} <b>h</b>${icon('down')}${sep}ω<span>${n('0.27857')} – ${n('1.6714')} ${rad}</span>${sep}<span class="box">${icon('tick')}</span>${t('Окружность','Unit circle')}`:
     step?`${t('Выход','Output')} <b>y</b>${icon('down')}${sep}${t('Полоса','Band')} <b>±5 %</b>${sep}${t('Интервал','Interval')} <b>0 – 12 ${sec}</b>`:
     `${t('Разомкнутая и замкнутая системы','Open and closed loops')}`
   const legend=analysis?`<b>×</b>${t('Полюсы','Poles')} <b>○</b>${t('Нули','Zeros')} <b class="root-sign">✚</b>${t('Корни замкнутой системы','Closed-loop roots')}`:
     rows.map((r,i)=>`<span class="${i===selected?'badge':''}">${keyLine(color[i])}${freq?'τ':'K'} = ${n(r[0])}</span>`).join('')
   const summary = analysis ? `${legend}${spring}η = ${n("0.62073")}${sep}μ = ${n("2.4014")}` :
     `${badge}${spring}${facts.map(([label,reading])=>`<span>${label}<b>${reading}</b></span>`).join(sep)}`
   const selectedText=long?t('Передаточная функция разомкнутой системы с транспортным запаздыванием','Open-loop transfer function with transport delay'):title
   const plot=`<main>${dense?nav:''}<div class="title"><h1>${selectedText}</h1>${freq?icon('down'):''}${spring}${long?cmd("more"):tools}</div>
    <div class="settings">${controls}${spring}${status}</div>
    ${stale?`<div class="banner">${icon('clock')}${t('Данные графика и показателей устарели','Plot and metrics are outdated')} · A = ${value}${spring}<b>F9</b></div>`:''}
    <div id="chart"></div>
    <div class="legend">${dense?legend:summary}</div></main>`
   const footer=`<footer>${icon(stale?'clock':'ok')}${stale?t('Устарело','Outdated'):t('Система устойчива','Stable')}${sep}${t('Порядок','Order')} ${freq?t('7 (Паде 4)','7 (Padé 4)'):'3'}${sep}${t('Основной режим','Standard mode')}${spring}
   ${bad?t('Ошибка в поле A','Error in field A'):stale?t('Требуется пересчёт','Recalculate required'):t('Автопересчёт включён','Auto calculation on')}${sep}${t('Масштаб','Zoom')} 100 %</footer>`
   return `${header}<div class="workspace">${dense?left:nav}${plot}${right}</div>${footer}`
 }
 module.exports={model,page,scenes}
