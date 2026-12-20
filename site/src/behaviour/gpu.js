// One WebGPU device for the page's light layers (behaviour/loop-light.js, engine-light.js, gpu-light.js): asked for once, on the
// first layer that wants it, and shared. Rejects when the browser has no WebGPU or no adapter; each layer then falls back.
let devP = null;
export const gpuDevice = () => devP || (devP = (async () => {
  if (!navigator.gpu) throw new Error('no navigator.gpu');
  const a = await navigator.gpu.requestAdapter();
  if (!a) throw new Error('no adapter');
  // timestamp queries when offered: behaviour/gpu-light.js times its frames on the GPU for the checks (M.bench)
  return a.requestDevice({ requiredFeatures: a.features.has('timestamp-query') ? ['timestamp-query'] : [] });
})());
