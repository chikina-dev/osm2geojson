import { useRef } from 'react';

interface OutputDisplayProps {
  output: string;
}

export function OutputDisplay({ output }: OutputDisplayProps) {
  const linkRef = useRef<HTMLAnchorElement>(null);

  if (!output) return null;

  const handleDownload = () => {
    const blob = new Blob([output], { type: 'application/json' });
    const url = URL.createObjectURL(blob);

    if (linkRef.current) {
      linkRef.current.href = url;
      linkRef.current.click();
      URL.revokeObjectURL(url);
    }
  };

  return (
    <div className="bg-white/5 backdrop-blur-sm rounded-xl p-6 border border-white/10">
      <h2 className="text-2xl font-semibold mb-4 text-purple-300">Output</h2>
      <div className="flex justify-between items-center mb-4">
        <button
          onClick={handleDownload}
          className="bg-gradient-to-r from-green-600 to-emerald-600 hover:from-green-700 hover:to-emerald-700 text-white font-semibold py-2 px-6 rounded-lg transition-all transform hover:scale-105 active:scale-95 shadow-lg"
        >
          Download GeoJSON
        </button>
        <a
          ref={linkRef}
          download="output.geojson"
          className="hidden"
          aria-hidden="true"
        />
        <span className="text-sm text-slate-400">
          {(output.length / 1024).toFixed(2)} KB
        </span>
      </div>
      <textarea
        value={output}
        readOnly
        rows={15}
        className="w-full bg-black/30 border border-white/10 rounded-lg p-4 text-slate-300 font-mono text-sm resize-y focus:outline-none focus:border-purple-500/50"
      />
    </div>
  );
}
