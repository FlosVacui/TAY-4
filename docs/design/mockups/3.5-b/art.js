// Векторные обозначения этапа А для прототипа.
 const paths = {
   logo:'M1 13H5L9 3L14 21L18 11H23',
   open:'M3 19V5H9L12 8H20V11M3 19L6 11H22L19 19Z',
   save:'M4 3H16L21 8V21H4ZM8 3V10H16V3M8 21V14H17V21',
   back:'M9 5L3 11L9 17M3 11H14Q21 11 21 19',
   run:'M6 3L20 12L6 21Z',
   pin:'M14 3L21 10L18 11L13 16L12 20L4 12L8 11L13 6ZM8 16L3 21',
   export:'M12 16V3M7 8L12 3L17 8M4 14V21H20V14',
   screen:'M3 4H21V17H3ZM12 17V21M8 21H16M6 13L10 9L13 12L18 7',
   menu:'M3 6H21M3 12H21M3 18H21',
   down:'M6 9L12 15L18 9', next:'M9 6L15 12L9 18', up:'M6 15L12 9L18 15',
   more:'M5 11H6V12H5ZM12 11H13V12H12ZM19 11H20V12H19Z',
   panel:'M3 4H21V20H3ZM10 4V20M14 10L16 12L14 14',
   fit:'M4 9V4H9M15 4H20V9M20 15V20H15M9 20H4V15',
   zoom:'M16 16L21 21M10 7V13M7 10H13M17 10A7 7 0 1 1 3 10A7 7 0 1 1 17 10',
   pointer:'M4 3L20 12L13 14L10 21Z',
   grid:'M3 3H21V21H3ZM12 3V21M3 12H21',
   tune:'M3 7H8M12 7H21M3 17H13M17 17H21M8 4H12V10H8ZM13 14H17V20H13Z',
   ok:'M21 12A9 9 0 1 1 3 12A9 9 0 1 1 21 12M8 12L11 15L16 9',
   tick:'M5 12L10 17L19 7',
   clock:'M21 12A9 9 0 1 1 3 12A9 9 0 1 1 21 12M12 6V12L16 14',
   warning:'M12 3L22 20H2ZM12 9V13M12 16V16.5',
   system:'M3 5H10V11H3ZM14 13H21V19H14ZM10 8H18V13M14 16H6V11',
   roots:'M3 12H21M14 3V21M4 5L9 10M9 5L4 10M4 14L9 19M9 14L4 19',
   routh:'M3 4H21V20H3ZM3 10H21M3 15H21M10 4V20',
   freq:'M2 12H22M12 2V22M21 12C16 1 3 4 3 12C3 20 16 21 16 14Q16 10 12 12',
   process:'M3 3V21H22M3 18C7 18 5 4 9 4S12 14 16 11Q18 9 22 10',
   minimum:'M3 4Q11 36 21 4M11 20V12M8 15H14',
   analysis:'M4 19V11H7V19ZM11 19V4H14V19ZM18 19V8H21V19Z',
   file:'M5 2H14L20 8V22H5ZM14 2V8H20M9 13H16M9 17H14',
   close:'M6 6L18 18M6 18L18 6',
   layers:'M2 8L12 3L22 8L12 13ZM2 12L12 17L22 12M2 16L12 21L22 16'
 }
 const icon = key => `<svg class="icon ${key}" viewBox="0 0 24 24" aria-hidden="true"><path d="${paths[key]}"/></svg>`

 // Позиции и направление связей по FR-SCH-001, порядок R → N.
 function scheme(swap){
   const block=(x,y,k)=>`<g class="block ${k}" data-act="prop:${k}"><rect x="${x-16}" y="${y-12}" width="32" height="24" rx="4"/><text x="${x}" y="${y+5}">${k}</text></g>`
   const sum=(x,y)=>`<circle class="sum" cx="${x}" cy="${y}" r="7"/><path d="M${x-4} ${y}h8m-4 -4v8"/>`
   const wire=d=>`<path marker-end="url(#end)" d="${d}"/>`
   return `<svg class="scheme" viewBox="0 0 320 144">
   <defs><marker id="end" viewBox="0 0 6 6" refX="5.6" refY="3" markerWidth="5" markerHeight="5" orient="auto"><path d="M0 0L6 3L0 6Z"/></marker></defs>
   ${['M13 38H29','M43 38H60','M74 38H86','M118 38H143','M150 17V31','M157 38H170','M202 38H228','M260 38H273','M280 17V31','M287 38H317','M214 38V81H172','M140 81H67V45','M299 38V121H244','M237 100V114','M230 121H172','M140 121H36V45'].map(wire).join('')}
   ${[36,67,150,280].map(x=>sum(x,38)).join('')}${sum(237,121)}
   ${block(102,38,swap?'N':'R')}${block(186,38,swap?'R':'N')}${block(244,38,'W')}${block(156,81,'G')}${block(156,121,'H')}
   ${[128,214,299].map(x=>`<circle class="joint" cx="${x}" cy="38" r="2.6"/>`).join('')}
   ${[[6,42,'f'],[128,29,'x'],[214,29,'u'],[150,13,'v'],[280,13,'g'],[308,29,'y'],[237,96,'z'],[90,113,'h'],[26,61,'−'],[57,61,'−']].map(([x,y,k])=>`<text x="${x}" y="${y}">${k}</text>`).join('')}
   </svg>`
 }
 function symbol(i,x,y){
   if(i==='Family')return `<path class="familyMark" d="M${x-3} ${y-4}l5 4-5 4"/>`
   const parts=['<circle r="4"/>','<rect x="-3.6" y="-3.6" width="7.2" height="7.2"/>','<path d="M0 -4.8L4.6 3.4H-4.6Z"/>','<path d="M0 -5L5 0L0 5L-5 0Z"/>','<path d="M-3.5 -3.5L3.5 3.5M-3.5 3.5L3.5 -3.5"/>',
     '<path d="M-5 0H5M0 -5V5"/>','<path d="M0 5L4.6 -3.4H-4.6Z"/>',
     '<path d="M0 -5V5M-4.3 2.5L4.3 -2.5M-4.3 -2.5L4.3 2.5"/>','<path d="M-4 -4L4 4V-4L-4 4Z"/>']
   return `<g class="symbol c${i}" transform="translate(${x} ${y})">${parts[i]}</g>`
 }
 function keyLine(i){
   return `<svg class="key" viewBox="0 0 32 14"><path class="trace c${i}" d="M0 7H32"/>${symbol(i,16,7)}</svg>`
 }
