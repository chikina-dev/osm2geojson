
const fs = require('fs');
const path = require('path');
const { Writable } = require('stream');
const { styleText } = require('node:util');

const PUBLIC_DIR = path.join(__dirname, '../public');
const OUTPUT_DIR = path.join(__dirname, '../output');

function printProgress(msg) {
  process.stdout.write(`\r${styleText(['cyan', 'bold'], '[INFO]')} ${msg}`);
}

function createTrackingStream(outputPath) {
  const fileStream = fs.createWriteStream(outputPath);
  let writtenBytes = 0;
  const trackingStream = new Writable({
    write(chunk, encoding, callback) {
      writtenBytes += chunk.length;
      process.stdout.write(`\r${styleText(['cyan', 'bold'], '[INFO]')} Writing... ${Math.round(writtenBytes / 1024)} KB`);
      fileStream.write(chunk, encoding, callback);
    },
    final(callback) {
      fileStream.end(callback);
    }
  });
  return Writable.toWeb(trackingStream);
}

if (!fs.existsSync(OUTPUT_DIR)) {
  fs.mkdirSync(OUTPUT_DIR);
}

async function runTests() {
  const { default: init, convert_osm_xml_to_geojson_stream, convert_osm_pbf_to_geojson_stream } = await import('../wasm-src/pkg/osm2geojson_wasm.js');

  const wasmPath = path.join(__dirname, '../wasm-src/pkg/osm2geojson_wasm_bg.wasm');
  const wasmBuffer = fs.readFileSync(wasmPath);
  await init(wasmBuffer);

  console.log(`${styleText('bold', 'GeoJSON Conversion Tests (Stream Mode)')}\n`);

  // Test XML
  try {
    const xmlPath = path.join(PUBLIC_DIR, 'map(1).osm');
    printProgress(`Reading XML: ${path.basename(xmlPath)}...`);

    if (fs.existsSync(xmlPath)) {
      const xmlData = fs.readFileSync(xmlPath, 'utf8');
      process.stdout.write(` ${styleText('green', 'Done')}\n`);

      const outputPath = path.join(OUTPUT_DIR, 'map(1).json');
      printProgress(`Initializing output stream to ${path.basename(outputPath)}...`);

      const webStream = createTrackingStream(outputPath);
      process.stdout.write(` ${styleText('green', 'Done')}\n`);

      printProgress("Starting conversion (WASM)...");
      console.time("Conversion Time");
      await convert_osm_xml_to_geojson_stream(xmlData, webStream);

      console.log(""); // Newline
      console.timeEnd("Conversion Time");
      console.log(`${styleText(['green', 'bold'], 'XML Conversion completed!')}`);
      console.log(`Saved to ${outputPath}\n`);
    } else {
      console.log('XML file not found.');
    }
  } catch (e) {
    console.error('\nXML Conversion Failed:', e);
  }

  // Test PBF
  try {
    const pbfPath = path.join(PUBLIC_DIR, 'kansai-260105.osm.pbf');
    printProgress(`Reading PBF: ${path.basename(pbfPath)}...`);

    if (fs.existsSync(pbfPath)) {
      const pbfData = fs.readFileSync(pbfPath);
      const buffer = new Uint8Array(pbfData);
      process.stdout.write(` ${styleText('green', 'Done')}\n`);

      const outputPath = path.join(OUTPUT_DIR, 'kansai.json');
      printProgress(`Initializing output stream to ${path.basename(outputPath)}...`);

      const webStream = createTrackingStream(outputPath);
      process.stdout.write(` ${styleText('green', 'Done')}\n`);

      printProgress("Starting conversion (WASM)...");
      console.time("Conversion Time");
      await convert_osm_pbf_to_geojson_stream(buffer, webStream);

      console.log(""); // Newline
      console.timeEnd("Conversion Time");
      console.log(`${styleText(['green', 'bold'], 'PBF Conversion completed!')}`);
      console.log(`Saved to ${outputPath}\n`);
    } else {
      console.log('PBF file not found.');
    }
  } catch (e) {
    console.error('\nPBF Conversion Failed:', e);
  }
}

runTests();
