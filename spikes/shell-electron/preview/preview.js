// Окно предпросмотра: настройки листа → PDF (printToPDF) → просмотр и печать.
const f = document.getElementById('f');
const opts = () => ({
  landscape: f.landscape.value === '1',
  pageSize: f.pageSize.value,
  margin: Number(f.margin.value),
  scale: Number(f.scale.value),
});
async function render() {
  const t0 = performance.now();
  const r = await window.preview.render(opts());
  document.getElementById('doc').src = r.url;
  document.getElementById('info').textContent = `PDF ${Math.round(r.bytes / 1024)} КБ за ${Math.round(performance.now() - t0)} мс`;
}
f.addEventListener('change', render);
document.getElementById('print').onclick = async () => {
  document.getElementById('info').textContent = await window.preview.print(opts());
};
document.getElementById('save').onclick = async () => {
  document.getElementById('info').textContent = await window.preview.save();
};
addEventListener('keydown', (e) => { if (e.key === 'Escape') window.close(); });
render();
