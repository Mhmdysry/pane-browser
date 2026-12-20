(() => {
  if (globalThis.__paneReturnVideo) return true;
  const area = el => el.clientWidth * el.clientHeight;
  const candidates = [...document.querySelectorAll('video')].filter(el =>
    el.currentSrc || el.srcObject || el.readyState > 0);
  candidates.sort((a,b) => Number(a.paused) - Number(b.paused) || area(b) - area(a));
  const video = candidates[0];
  if (!video) return false;
  const controls = video.controls;
  const nodes = [];
  for (let node = video; node; node = node.parentElement) {
    nodes.push(node);
    node.setAttribute('data-pane-pip', node === video ? 'video' : 'parent');
  }
  const css = document.createElement('style');
  css.textContent = [
    '[data-pane-pip=parent] { overflow: hidden !important; background: black !important; transform: none !important; filter: none !important; perspective: none !important; clip-path: none !important; contain: none !important; }',
    '[data-pane-pip=parent] > :not([data-pane-pip]) { visibility:hidden !important; pointer-events:none !important }',
    'video[data-pane-pip=video] { visibility:visible !important; position:fixed !important; inset:0 !important; margin:0 !important; z-index:2147483647 !important; width:100vw !important; height:100vh !important; max-width:none !important; max-height:none !important; object-fit:contain !important; background:black !important; transform:none !important; pointer-events:auto !important; }'
  ].join('\n');
  document.documentElement.append(css);
  video.controls = true;
  globalThis.__paneReturnVideo = () => {
    css.remove();
    for (const node of nodes) node.removeAttribute('data-pane-pip');
    video.controls = controls;
    delete globalThis.__paneReturnVideo;
  };
  return true;
})()
