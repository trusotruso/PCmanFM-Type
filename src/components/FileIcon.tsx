import React from 'react';
import {
  File,
  FileArchive,
  FileAudio,
  FileCode2,
  FileImage,
  FileSpreadsheet,
  FileText,
  FileVideo,
  Flame,
  Folder,
  FolderOpen,
  Settings2,
} from 'lucide-react';
import type { FsMimeCategory } from '../types/fs';

interface FileIconProps {
  mime: FsMimeCategory;
  name?: string;
  size?: number;
  expanded?: boolean;
  className?: string;
}

export const FileIcon: React.FC<FileIconProps> = ({
  mime,
  name,
  size = 16,
  expanded = false,
  className = '',
}) => {
  const stroke = 1.75;
  switch (mime) {
    case 'folder': {
      const Icon = expanded ? FolderOpen : Folder;
      return (
        <Icon
          size={size}
          strokeWidth={stroke}
          className={`shrink-0 text-blue-600 dark:text-blue-400 ${className}`}
          fill="currentColor"
          fillOpacity={0.16}
        />
      );
    }
    case 'blood':
      return (
        <Flame
          size={size}
          strokeWidth={stroke}
          className={`shrink-0 text-rose-600 dark:text-rose-400 ${className}`}
        />
      );
    case 'code':
      return (
        <FileCode2
          size={size}
          strokeWidth={stroke}
          className={`shrink-0 text-sky-600 dark:text-sky-400 ${className}`}
        />
      );
    case 'config':
      return (
        <Settings2
          size={size}
          strokeWidth={stroke}
          className={`shrink-0 text-slate-500 dark:text-slate-400 ${className}`}
        />
      );
    case 'markdown':
    case 'text':
      if (name && name.toLowerCase().endsWith('.csv')) {
        return (
          <FileSpreadsheet
            size={size}
            strokeWidth={stroke}
            className={`shrink-0 text-emerald-600 dark:text-emerald-400 ${className}`}
          />
        );
      }
      return (
        <FileText
          size={size}
          strokeWidth={stroke}
          className={`shrink-0 text-slate-600 dark:text-slate-300 ${className}`}
        />
      );
    case 'image':
      return (
        <FileImage
          size={size}
          strokeWidth={stroke}
          className={`shrink-0 text-amber-600 dark:text-amber-400 ${className}`}
        />
      );
    case 'audio':
      return (
        <FileAudio
          size={size}
          strokeWidth={stroke}
          className={`shrink-0 text-teal-600 dark:text-teal-400 ${className}`}
        />
      );
    case 'video':
      return (
        <FileVideo
          size={size}
          strokeWidth={stroke}
          className={`shrink-0 text-indigo-600 dark:text-indigo-400 ${className}`}
        />
      );
    case 'archive':
      return (
        <FileArchive
          size={size}
          strokeWidth={stroke}
          className={`shrink-0 text-orange-600 dark:text-orange-400 ${className}`}
        />
      );
    case 'pdf':
      return (
        <FileText
          size={size}
          strokeWidth={stroke}
          className={`shrink-0 text-red-600 dark:text-red-400 ${className}`}
        />
      );
    default:
      return (
        <File
          size={size}
          strokeWidth={stroke}
          className={`shrink-0 text-slate-500 dark:text-slate-400 ${className}`}
        />
      );
  }
};
