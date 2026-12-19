// One WebGPU device for the page's light layers (behaviour/loop-light.js, behaviour/engine-light.js): asked for once, on the
// first layer that wants it, and shared. Rejects when the browser has no WebGPU or no adapter; each layer then falls back.
let devP = null;
export const gpuDevice = () => devP || (devP = (async () => {
  if (!navigator.gpu) throw new Error('no navigator.gpu');
  const a = await navigator.gpu.requestAdapter();
  if (!a) throw new Error('no adapter');
  return a.requestDevice();
})());
