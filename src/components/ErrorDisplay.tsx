import { useConversion } from '../contexts/ConversionContext';

export function ErrorDisplay() {
  const { error } = useConversion();

  if (!error) return null;

  return (
    <div className="bg-red-500/10 border border-red-500/30 rounded-lg p-4 mb-6 backdrop-blur-sm">
      <p className="text-red-400">
        <strong className="font-semibold">Error:</strong> {error}
      </p>
    </div>
  );
}
