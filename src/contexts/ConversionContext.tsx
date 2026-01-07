import { createContext, useContext, useState, useCallback, type ReactNode } from 'react';
import { convertFileToStream, downloadStream } from '../lib/converter';

export const FileType = {
  XML: Symbol('xml'),
  PBF: Symbol('pbf'),
} as const;

export type FileTypeSymbol = typeof FileType[keyof typeof FileType];

interface ConversionContextType {
  file: File | null;
  fileType: FileTypeSymbol | null;
  loading: boolean;
  progress: number;
  error: string;
  setFile: (file: File | null) => void;
  convertAndDownload: () => Promise<void>;
}

const ConversionContext = createContext<ConversionContextType | undefined>(undefined);

function detectFileType(file: File): FileTypeSymbol {
  const name = file.name.toLowerCase();
  if (name.endsWith('.pbf')) {
    return FileType.PBF;
  }
  return FileType.XML;
}

export function ConversionProvider({ children }: { children: ReactNode }) {
  const [file, setFileState] = useState<File | null>(null);
  const [fileType, setFileType] = useState<FileTypeSymbol | null>(null);
  const [loading, setLoading] = useState(false);
  const [progress, setProgress] = useState(0);
  const [error, setError] = useState('');

  const setFile = useCallback((newFile: File | null) => {
    setFileState(newFile);
    setFileType(newFile ? detectFileType(newFile) : null);
  }, []);

  const convertAndDownload = useCallback(async () => {
    if (!file) {
      setError('No file selected');
      return;
    }

    setLoading(true);
    setError('');
    setProgress(0);

    try {
      const stream = await convertFileToStream(file, setProgress);
      const outputFilename = file.name.replace(/\.(osm|xml|pbf|osm.pbf)$/, '.geojson');
      await downloadStream(stream, outputFilename);
    } catch (err) {
      setError(`Conversion failed: ${err}`);
    } finally {
      setLoading(false);
      setProgress(0);
    }
  }, [file]);

  return (
    <ConversionContext.Provider
      value={{
        file,
        fileType,
        loading,
        progress,
        error,
        setFile,
        convertAndDownload,
      }}
    >
      {children}
    </ConversionContext.Provider>
  );
}

export function useConversion() {
  const context = useContext(ConversionContext);
  if (!context) {
    throw new Error('useConversion must be used within ConversionProvider');
  }
  return context;
}
