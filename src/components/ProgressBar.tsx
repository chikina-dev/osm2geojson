import { useConversion } from '../contexts/ConversionContext';

export function ProgressBar() {
  const { loading, progress } = useConversion();

  if (!loading) return null;

  return (
    <div className="mb-6 bg-white/5 backdrop-blur-sm rounded-lg p-4 border border-white/10">
      <div className="flex items-center justify-between mb-2">
        <span className="text-sm text-slate-300">Processing...</span>
        <span className="text-sm text-slate-300">{progress.toFixed(0)}%</span>
      </div>
      <div className="w-full bg-slate-700 rounded-full h-2">
        <div
          className="bg-gradient-to-r from-purple-600 to-pink-600 h-2 rounded-full transition-all duration-300"
          style={{ width: `${progress}%` }}
        />
      </div>
    </div>
  );
}
