// Browser-side BEN3 AI Background Eraser via ONNX Runtime Web (WebGPU / WASM).
// Loads geek-at/BEN3-ONNX (model_fp16.onnx) from /api/ben3/model once and caches the session.

const ORT_VER = '1.31.1';
const ORT_CDN_BASE = `https://cdn.jsdelivr.net/npm/onnxruntime-web@${ORT_VER}/dist/`;
const INPUT_SIZE = 1024;
const MEAN = [0.485, 0.456, 0.406];
const STD = [0.229, 0.224, 0.225];

let ortPromise = null;
let modelBufferPromise = null;
let activeSession = null; // { backend, ort, sess }
let activeProvider = '';
const brokenBackends = new Set();

async function loadOrt() {
  if (ortPromise) return ortPromise;
  ortPromise = (async () => {
    let mod;
    try {
      mod = await import(`${ORT_CDN_BASE}ort.webgpu.min.mjs`);
    } catch {
      mod = await import(`${ORT_CDN_BASE}ort.min.mjs`);
    }
    const ort = mod.default || mod;
    if (ort?.env?.wasm) {
      ort.env.wasm.wasmPaths = ORT_CDN_BASE;
      ort.env.wasm.numThreads = (typeof self !== 'undefined' && self.crossOriginIsolated)
        ? Math.min(navigator.hardwareConcurrency || 4, 8)
        : 1;
    }
    return ort;
  })();
  return ortPromise;
}

async function getModelBuffer(onStatus) {
  if (modelBufferPromise) return modelBufferPromise;
  modelBufferPromise = (async () => {
    onStatus?.('Loading BEN3 model (~217 MB)…');
    try {
      const resp = await fetch('/api/ben3/model');
      if (!resp.ok) throw new Error(`HTTP ${resp.status} loading BEN3 model`);
      return await resp.arrayBuffer();
    } catch (err) {
      modelBufferPromise = null;
      throw err;
    }
  })();
  return modelBufferPromise;
}

async function availableBackends() {
  const list = [];
  try {
    if (typeof navigator !== 'undefined' && navigator.gpu) {
      const adapter = await navigator.gpu.requestAdapter();
      if (adapter && !brokenBackends.has('webgpu')) list.push('webgpu');
    }
  } catch {
    // WebGPU unavailable; fall back to WASM
  }
  if (!brokenBackends.has('wasm')) list.push('wasm');
  return list.length ? list : ['wasm'];
}

async function dropActiveSession() {
  const old = activeSession;
  activeSession = null;
  if (old?.sess && typeof old.sess.release === 'function') {
    await old.sess.release().catch(() => {});
  }
}

async function getSessionForBackend(backend, onStatus) {
  if (activeSession && activeSession.backend === backend) {
    return activeSession;
  }
  await dropActiveSession();
  onStatus?.('Loading ONNX runtime…');
  const ort = await loadOrt();
  const modelBuf = await getModelBuffer(onStatus);
  onStatus?.(`Preparing BEN3 (${backend.toUpperCase()})…`);
  const sess = await ort.InferenceSession.create(modelBuf, {
    executionProviders: [backend],
    graphOptimizationLevel: 'all',
  });
  activeProvider = backend === 'webgpu' ? 'WebGPU' : 'WASM';
  activeSession = { backend, ort, sess };
  return activeSession;
}

export function getBen3RuntimeInfo() {
  return { provider: activeProvider, loaded: !!activeSession };
}

function loadImgElement(src) {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error('Failed to load image for BEN3'));
    img.src = src;
  });
}

export async function runBen3OnImage(imgOrUrl, onStatus) {
  const t0 = performance.now();
  const img = typeof imgOrUrl === 'string' ? await loadImgElement(imgOrUrl) : imgOrUrl;
  const sw = img.naturalWidth || img.width || INPUT_SIZE;
  const sh = img.naturalHeight || img.height || INPUT_SIZE;

  const work = document.createElement('canvas');
  work.width = INPUT_SIZE;
  work.height = INPUT_SIZE;
  const wctx = work.getContext('2d', { willReadFrequently: true });
  wctx.drawImage(img, 0, 0, INPUT_SIZE, INPUT_SIZE);
  const rgba = wctx.getImageData(0, 0, INPUT_SIZE, INPUT_SIZE).data;

  const plane = INPUT_SIZE * INPUT_SIZE;
  const tensorData = new Float32Array(3 * plane);
  for (let i = 0; i < plane; i++) {
    const p = i * 4;
    tensorData[i] = (rgba[p] / 255 - MEAN[0]) / STD[0];
    tensorData[plane + i] = (rgba[p + 1] / 255 - MEAN[1]) / STD[1];
    tensorData[2 * plane + i] = (rgba[p + 2] / 255 - MEAN[2]) / STD[2];
  }

  const candidates = await availableBackends();
  let alphaData = null;
  let usedBackend = candidates[0];
  let lastErr = null;

  for (const backend of candidates) {
    try {
      const { ort, sess } = await getSessionForBackend(backend, onStatus);
      onStatus?.(`Running BEN3 (${backend.toUpperCase()})…`);
      const inputName = sess.inputNames?.[0] || 'input';
      const inputTensor = new ort.Tensor('float32', tensorData, [1, 3, INPUT_SIZE, INPUT_SIZE]);
      const results = await sess.run({ [inputName]: inputTensor });
      const outName = sess.outputNames?.[0] || 'alpha';
      const alphaTensor = results[outName] || Object.values(results)[0];
      const rawData = typeof alphaTensor.getData === 'function'
        ? await alphaTensor.getData()
        : alphaTensor.data;
      const copy = new Float32Array(rawData);
      for (const t of Object.values(results)) {
        if (t && typeof t.dispose === 'function') t.dispose();
      }
      if (typeof inputTensor.dispose === 'function') inputTensor.dispose();

      let minV = Infinity;
      let maxV = -Infinity;
      for (let i = 0; i < plane; i++) {
        const v = copy[i];
        if (v < minV) minV = v;
        if (v > maxV) maxV = v;
      }
      if (!(maxV - minV >= 0.05) && backend === 'webgpu') {
        console.warn(`[BEN3] WebGPU returned degenerate mask (min=${minV}, max=${maxV}); falling back to WASM`);
        brokenBackends.add('webgpu');
        await dropActiveSession();
        continue;
      }
      alphaData = copy;
      usedBackend = backend;
      break;
    } catch (err) {
      lastErr = err;
      console.warn(`[BEN3] ${backend} failed:`, err);
      brokenBackends.add(backend);
      await dropActiveSession();
    }
  }

  if (!alphaData) {
    throw lastErr || new Error('BEN3 inference failed on all backends');
  }

  const maskCanvas = document.createElement('canvas');
  maskCanvas.width = INPUT_SIZE;
  maskCanvas.height = INPUT_SIZE;
  const mctx = maskCanvas.getContext('2d');
  const mImg = mctx.createImageData(INPUT_SIZE, INPUT_SIZE);
  const md = mImg.data;
  for (let i = 0; i < plane; i++) {
    const v = Math.max(0, Math.min(255, Math.round(alphaData[i] * 255)));
    const p = i * 4;
    md[p] = v;
    md[p + 1] = v;
    md[p + 2] = v;
    md[p + 3] = 255;
  }
  mctx.putImageData(mImg, 0, 0);

  // Downscale to match source aspect (max 512px) for fast PNG upload to backend
  const maxDim = 512;
  const scale = Math.min(1, maxDim / Math.max(sw, sh, 1));
  const outW = Math.max(1, Math.round(sw * scale));
  const outH = Math.max(1, Math.round(sh * scale));
  const outCanvas = document.createElement('canvas');
  outCanvas.width = outW;
  outCanvas.height = outH;
  const octx = outCanvas.getContext('2d');
  octx.imageSmoothingEnabled = true;
  octx.drawImage(maskCanvas, 0, 0, outW, outH);

  return {
    maskDataUrl: outCanvas.toDataURL('image/png'),
    provider: usedBackend === 'webgpu' ? 'WebGPU' : 'WASM',
    elapsedMs: Math.round(performance.now() - t0),
  };
}
