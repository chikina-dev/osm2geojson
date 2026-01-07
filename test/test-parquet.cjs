
const fs = require('fs');
const path = require('path');
const { Writable } = require('stream');
const { styleText } = require('node:util');

// WASM loaded dynamically in runTest

const INPUT_FILE = path.resolve(__dirname, '../public/map(1).osm');
const OUTPUT_FILE = path.resolve(__dirname, '../output/output.parquet');

function printProgress(msg) {
  process.stdout.write(`\r${styleText(['cyan', 'bold'], '[INFO]')} ${msg}`);
}

// Ensure output directory exists
const outputDir = path.dirname(OUTPUT_FILE);
if (!fs.existsSync(outputDir)) {
  fs.mkdirSync(outputDir, { recursive: true });
}

// Clean up previous run
if (fs.existsSync(OUTPUT_FILE)) {
  fs.unlinkSync(OUTPUT_FILE);
}

async function runTest() {
  try {
    console.log(`${styleText('bold', 'Geoparquet Conversion Test')}\n`);

    const { default: init, convert_osm_xml_to_geoparquet } = await import('../wasm-src/pkg/osm2geojson_wasm.js');

    // Load WASM buffer manually for Node environment
    const wasmPath = path.resolve(__dirname, '../wasm-src/pkg/osm2geojson_wasm_bg.wasm');
    const wasmBuffer = fs.readFileSync(wasmPath);
    await init(wasmBuffer);

    printProgress(`Reading input: ${path.basename(INPUT_FILE)}...`);
    if (!fs.existsSync(INPUT_FILE)) {
      console.error("\nInput file not found!");
      process.exit(1);
    }
    const xmlContent = fs.readFileSync(INPUT_FILE, 'utf-8');
    process.stdout.write(` ${styleText('green', 'Done')}\n`);

    printProgress("Initializing output stream...");
    const fileStream = fs.createWriteStream(OUTPUT_FILE);

    // Wrap stream to count bytes as progress
    let writtenBytes = 0;
    const trackingStream = new Writable({
      write(chunk, encoding, callback) {
        writtenBytes += chunk.length;
        // Simple progress indicator: shows bytes written
        process.stdout.write(`\r${styleText(['cyan', 'bold'], '[INFO]')} Writing... ${Math.round(writtenBytes / 1024)} KB`);
        fileStream.write(chunk, encoding, callback);
      },
      final(callback) {
        fileStream.end(callback);
      }
    });

    const webStream = Writable.toWeb(trackingStream);
    process.stdout.write(` ${styleText('green', 'Done')}\n`);

    printProgress("Starting conversion (WASM)...");
    console.time("Conversion Time");

    // Spinner or just let the tracking stream update
    await convert_osm_xml_to_geoparquet(xmlContent, webStream);

    console.log(""); // Newline because of progress
    console.timeEnd("Conversion Time");
    console.log(`${styleText(['green', 'bold'], 'Conversion completed!')}`);

    if (fs.existsSync(OUTPUT_FILE)) {
      const stats = fs.statSync(OUTPUT_FILE);
      console.log(`\n${styleText('bold', 'Verification:')}`);
      console.log(`  File: ${OUTPUT_FILE}`);
      console.log(`  Size: ${stats.size} bytes`);

      // Basic check for magic bytes "PAR1"
      const fd = fs.openSync(OUTPUT_FILE, 'r');
      const footBuffer = Buffer.alloc(4);
      fs.readSync(fd, footBuffer, 0, 4, stats.size - 4);
      const headBuffer = Buffer.alloc(4);
      fs.readSync(fd, headBuffer, 0, 4, 0);
      fs.closeSync(fd);

      if (headBuffer.toString() === 'PAR1' && footBuffer.toString() === 'PAR1') {
        console.log(`  Magic Bytes: ${styleText('green', 'OK (PAR1)')}`);
      } else {
        console.error(`  Magic Bytes: ${styleText('red', 'FAILED')}`);
        console.error(`  Start: ${headBuffer.toString()}`);
        console.error(`  End: ${footBuffer.toString()}`);
        process.exit(1);
      }

    } else {
      console.error("Error: Output file not found.");
      process.exit(1);
    }
  } catch (e) {
    console.error("\nConversion failed:", e);
    process.exit(1);
  }
}

runTest();
