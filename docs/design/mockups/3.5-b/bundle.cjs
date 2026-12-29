// Переносимый файл без сети. Лицензия и журнал шрифта входят в архив страницы.
const fs=require('node:fs')
const path=require('node:path')
const read=(file,encoding='utf8')=>fs.readFileSync(path.resolve(__dirname,file),encoding)
const css=read('../../tokens/tokens.css')+read('style.css').replace('fonts/NotoSans-Regular.ttf',
  'data:font/ttf;base64,'+read('fonts/NotoSans-Regular.ttf','base64'))
const out=read('index.html').replace(/<link rel="stylesheet".+\n<link rel="stylesheet".+/,()=>'<style>'+css+'</style>')
 .replace(/<script src="([^"]+)"><\/script>/g,(_,name)=>'<script>'+read(name).replaceAll('</script>', '<\\/script>')+'</script>')
 .replace('</body>',()=>'<template id="font-license">'+['OFL.txt','FONTLOG.txt'].map(file=>
  '<pre>'+read('fonts/'+file).replaceAll('&','&amp;').replaceAll('<','&lt;')+'</pre>').join('')+'</template></body>')
const root=path.resolve(__dirname,'../../../../.scratch')
fs.mkdirSync(root,{recursive:true})
fs.writeFileSync(path.join(root,'TAU-4-B.html'),out)
