import { ConversionProvider, FileType, useConversion } from './contexts/ConversionContext';
import { ProgressBar } from './components/ProgressBar';
import { ErrorDisplay } from './components/ErrorDisplay';

function ConverterContent() {
  const { file, fileType, setFile, convertAndDownload, loading } = useConversion();

  const getFileTypeLabel = () => {
    if (!fileType) return '';
    return fileType === FileType.XML ? 'XML' : 'PBF';
  };

  return (
    <div className="min-h-screen bg-gradient-to-br from-slate-900 via-purple-900 to-slate-900">
      <div className="container mx-auto px-4 py-8 max-w-4xl">
        <h1 className="text-5xl font-bold text-center mb-12 bg-gradient-to-r from-purple-400 to-pink-400 bg-clip-text text-transparent">
          OSM to GeoJSON Converter
        </h1>

        <ProgressBar />

        <div className="bg-white/5 backdrop-blur-sm rounded-xl p-8 border border-white/10">
          <h2 className="text-2xl font-semibold mb-6 text-purple-300">Select File</h2>

          <input
            type="file"
            accept=".osm,.xml,.pbf,.osm.pbf"
            onChange={(e) => setFile(e.target.files?.[0] || null)}
            className="block w-full text-sm text-slate-300 file:mr-4 file:py-2 file:px-4 file:rounded-lg file:border-0 file:text-sm file:font-semibold file:bg-purple-600 file:text-white hover:file:bg-purple-700 file:cursor-pointer cursor-pointer mb-6"
          />

          {file && (
            <div className="mb-6 p-4 bg-white/5 rounded-lg border border-white/10">
              <p className="text-sm text-slate-400 mb-1">Selected File:</p>
              <p className="text-lg text-slate-200 font-medium truncate">{file.name}</p>
              <p className="text-sm text-purple-400 mt-2">Type: {getFileTypeLabel()}</p>
            </div>
          )}

          <button
            onClick={convertAndDownload}
            disabled={loading || !file}
            className="w-full bg-gradient-to-r from-purple-600 to-pink-600 hover:from-purple-700 hover:to-pink-700 disabled:from-gray-600 disabled:to-gray-600 disabled:cursor-not-allowed text-white font-semibold py-4 px-6 rounded-lg transition-all transform hover:scale-105 active:scale-95 disabled:transform-none shadow-lg text-lg"
          >
            {loading ? 'Converting...' : 'Convert & Download'}
          </button>
        </div>

        <ErrorDisplay />
      </div>
    </div>
  );
}

function App() {
  return (
    <ConversionProvider>
      <ConverterContent />
    </ConversionProvider>
  );
}

export default App;
