type ConversionCallback = (chunk: string) => void;

let wasmModule: typeof import('../../wasm-src/pkg/osm2geojson_wasm.js') | null = null;

async function loadWasm() {
  if (!wasmModule) {
    wasmModule = await import('../../wasm-src/pkg/osm2geojson_wasm.js');
    await wasmModule.default();
  }
  return wasmModule;
}

export type ConversionInput = string | Uint8Array;

export async function* convertToGeoJson(input: ConversionInput): AsyncGenerator<string, void, unknown> {
  const wasm = await loadWasm();

  let buffer = '';
  const callback: ConversionCallback = (chunk: string) => {
    buffer += chunk;
  };

  if (typeof input === 'string') {
    wasm.convert_osm_xml(input, callback);
  } else {
    wasm.convert_osm_pbf(input, callback);
  }

  yield buffer;
}

// Stream-based conversion for large files
export async function convertFileToStream(
  file: File,
  onProgress?: (progress: number) => void
): Promise<ReadableStream<string>> {
  const wasm = await loadWasm();
  const isBinary = file.name.endsWith('.pbf');

  return new ReadableStream({
    async start(controller) {
      try {
        let chunks: string[] = [];

        const callback: ConversionCallback = (chunk: string) => {
          chunks.push(chunk);
          // Enqueue in batches to avoid too many small chunks
          if (chunks.length >= 10) {
            controller.enqueue(chunks.join(''));
            chunks = [];
          }
        };

        if (isBinary) {
          // For binary files, read in chunks to avoid loading entire file into memory
          const totalSize = file.size;
          let offset = 0;

          const reader = file.stream().getReader();
          const allChunks: Uint8Array[] = [];

          while (offset < totalSize) {
            const { done, value } = await reader.read();
            if (done) break;

            allChunks.push(value);
            offset += value.length;

            if (onProgress) {
              onProgress(Math.min(50, (offset / totalSize) * 50)); // First 50% is reading
            }
          }

          // Concatenate all chunks
          const totalLength = allChunks.reduce((acc, chunk) => acc + chunk.length, 0);
          const combined = new Uint8Array(totalLength);
          let position = 0;
          for (const chunk of allChunks) {
            combined.set(chunk, position);
            position += chunk.length;
          }

          wasm.convert_osm_pbf(combined, callback);
        } else {
          // For text files, read as text
          const text = await file.text();
          if (onProgress) onProgress(50);
          wasm.convert_osm_xml(text, callback);
        }

        // Flush remaining chunks
        if (chunks.length > 0) {
          controller.enqueue(chunks.join(''));
        }

        if (onProgress) onProgress(100);
        controller.close();
      } catch (error) {
        controller.error(error);
      }
    },
  });
}

// Download stream as file
export async function downloadStream(
  stream: ReadableStream<string>,
  filename: string
): Promise<void> {
  const reader = stream.getReader();
  const chunks: string[] = [];

  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;
      chunks.push(value);
    }

    const blob = new Blob(chunks, { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = filename;
    a.click();
    URL.revokeObjectURL(url);
  } finally {
    reader.releaseLock();
  }
}
