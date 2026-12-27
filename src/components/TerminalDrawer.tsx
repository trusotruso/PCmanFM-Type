import React, { useEffect, useRef, useState } from 'react';
import { Terminal, X } from 'lucide-react';
import type { FsNode, GtkSettings, KdeDevice } from '../types/fs';
import {
  formatBytes,
  getChildrenOf,
  joinPath,
  normalizePath,
  parentPath,
} from '../utils/fsHelpers';

interface TerminalDrawerProps {
  height: number;
  cwd: string;
  fsMap: Record<string, FsNode>;
  devices: KdeDevice[];
  gtkSettings: GtkSettings;
  showHidden: boolean;
  onClose: () => void;
  onNavigate: (path: string) => void;
  onMkdir: (dirPath: string) => void;
  onTouch: (filePath: string, content?: string) => void;
  onRemove: (path: string) => void;
  onPingDevice: (deviceId: string) => void;
  onSendFileToDevice: (deviceId: string, filePath: string) => void;
}

interface TermLine {
  id: number;
  text: string;
  tone?: 'cmd' | 'out' | 'err';
}

export const TerminalDrawer: React.FC<TerminalDrawerProps> = ({
  height,
  cwd,
  fsMap,
  devices,
  gtkSettings,
  showHidden,
  onClose,
  onNavigate,
  onMkdir,
  onTouch,
  onRemove,
  onPingDevice,
  onSendFileToDevice,
}) => {
  const [lines, setLines] = useState<TermLine[]>([
    { id: 1, text: 'Synced terminal ready. Type "help" for available commands.', tone: 'out' },
  ]);
  const [input, setInput] = useState('');
  const [cmdHistory, setCmdHistory] = useState<string[]>([]);
  const [histIdx, setHistIdx] = useState(-1);
  const idRef = useRef(2);
  const bottomRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  useEffect(() => {
    bottomRef.current?.scrollIntoView({ behavior: 'auto' });
  }, [lines]);

  const push = (text: string, tone: TermLine['tone'] = 'out') => {
    setLines((prev) => [...prev.slice(-180), { id: idRef.current++, text, tone }]);
  };

  const resolveArgPath = (arg: string) => {
    if (!arg) return cwd;
    if (arg === '..') return parentPath(cwd);
    if (arg === '~') return '/home/user';
    if (arg.startsWith('~/')) return normalizePath('/home/user/' + arg.slice(2));
    if (arg.startsWith('/') || arg.startsWith('kdeconnect://')) return normalizePath(arg);
    return normalizePath(joinPath(cwd, arg));
  };

  const runCommand = (raw: string) => {
    const trimmed = raw.trim();
    push(`user@workstation:${cwd.replace('/home/user', '~')}$ ${trimmed}`, 'cmd');
    if (!trimmed) return;

    setCmdHistory((prev) => [trimmed, ...prev.slice(0, 40)]);
    setHistIdx(-1);

    const parts = trimmed.match(/(?:[^\s"]+|"[^"]*")+/g)?.map((s) => s.replace(/^"|"$/g, '')) ?? [];
    const cmd = parts[0];
    const args = parts.slice(1);

    switch (cmd) {
      case 'clear':
        setLines([]);
        return;
      case 'pwd':
        push(cwd);
        return;
      case 'whoami':
        push('user');
        return;
      case 'uname':
        push('Linux workstation 6.12.8-arch1-1 x86_64 GNU/Linux');
        return;
      case 'help':
        push(
          [
            'Commands: pwd, ls [-la], cd <dir>, mkdir <dir>, touch <file>, cat <file>,',
            '          rm <path>, gtk-config, kdeconnect-cli --list-devices|--ping|--share,',
            '          whoami, uname -a, clear, help',
          ].join('\n')
        );
        return;
      case 'gtk-config':
        push(
          [
            `gtk-theme-name=${gtkSettings.themeName}`,
            `gtk-application-prefer-dark-theme=${gtkSettings.preferDarkTheme ?? 'auto'}`,
            `gtk-font-name=${gtkSettings.fontName} ${gtkSettings.fontSizePx}`,
            `gtk-icon-theme-name=${gtkSettings.iconThemeName}`,
            `gtk-enable-animations=${gtkSettings.enableAnimations}`,
          ].join('\n')
        );
        return;
      case 'ls': {
        const flags = args.filter((a) => a.startsWith('-')).join('');
        const targetArg = args.find((a) => !a.startsWith('-'));
        const target = resolveArgPath(targetArg || '');
        const showAll = flags.includes('a') || showHidden;
        const longFmt = flags.includes('l');
        const kids = getChildrenOf(fsMap, target, showAll).sort((a, b) =>
          a.name.localeCompare(b.name)
        );
        if (kids.length === 0) {
          push('(empty)');
          return;
        }
        if (longFmt) {
          push(
            kids
              .map(
                (k) =>
                  `${k.permissions}  ${k.owner.padEnd(6)} ${formatBytes(k.size).padStart(9)}  ${k.name}${
                    k.kind === 'folder' ? '/' : ''
                  }`
              )
              .join('\n')
          );
        } else {
          push(kids.map((k) => (k.kind === 'folder' ? `${k.name}/` : k.name)).join('  '));
        }
        return;
      }
      case 'cd': {
        const target = resolveArgPath(args[0] || '/home/user');
        const node = fsMap[target];
        if (!node || node.kind !== 'folder') {
          push(`cd: ${args[0] || target}: No such directory`, 'err');
          return;
        }
        onNavigate(target);
        return;
      }
      case 'mkdir': {
        if (!args[0]) {
          push('mkdir: missing operand', 'err');
          return;
        }
        const target = resolveArgPath(args[0]);
        onMkdir(target);
        return;
      }
      case 'touch': {
        if (!args[0]) {
          push('touch: missing file operand', 'err');
          return;
        }
        const target = resolveArgPath(args[0]);
        onTouch(target, '');
        return;
      }
      case 'cat': {
        if (!args[0]) {
          push('cat: missing file operand', 'err');
          return;
        }
        const target = resolveArgPath(args[0]);
        const node = fsMap[target];
        if (!node || node.kind !== 'file') {
          push(`cat: ${args[0]}: No such file`, 'err');
          return;
        }
        push(node.content ?? '[binary data]');
        return;
      }
      case 'rm': {
        if (!args[0]) {
          push('rm: missing operand', 'err');
          return;
        }
        const target = resolveArgPath(args[0]);
        if (!fsMap[target]) {
          push(`rm: cannot remove '${args[0]}': No such file or directory`, 'err');
          return;
        }
        onRemove(target);
        return;
      }
      case 'kdeconnect-cli': {
        if (args.includes('--list-devices') || args.includes('-l')) {
          push(
            devices
              .map(
                (d) =>
                  `- ${d.name}: ${d.id} (${d.online ? 'paired and reachable' : 'paired'}) · ${d.battery}%`
              )
              .join('\n')
          );
          return;
        }
        const pingIdx = args.indexOf('--ping');
        if (pingIdx !== -1 || args.includes('--ring')) {
          const devId = args[args.indexOf('-d') + 1] || args[pingIdx + 1] || devices[0]?.id;
          const dev = devices.find((d) => d.id === devId || d.name.toLowerCase() === devId?.toLowerCase());
          if (!dev) {
            push('kdeconnect-cli: device not found', 'err');
            return;
          }
          onPingDevice(dev.id);
          push(`Sent ping to ${dev.name}`);
          return;
        }
        const shareIdx = args.indexOf('--share');
        if (shareIdx !== -1 && args[shareIdx + 1]) {
          const devId = args[args.indexOf('-d') + 1] || devices.find((d) => d.online)?.id;
          const filePath = resolveArgPath(args[shareIdx + 1]);
          if (!devId || !fsMap[filePath]) {
            push('kdeconnect-cli: specify valid device (-d) and file', 'err');
            return;
          }
          onSendFileToDevice(devId, filePath);
          push(`Queued share of ${args[shareIdx + 1]} -> ${devId}`);
          return;
        }
        push('Usage: kdeconnect-cli --list-devices | --ping -d <id> | --share <file> -d <id>');
        return;
      }
      default:
        push(`${cmd}: command not found (try "help")`, 'err');
    }
  };

  return (
    <div
      style={{ height: `${height}px` }}
      className="fm-terminal shrink-0 border-t border-[var(--win-border-strong)] flex flex-col text-[#dce4ee]"
    >
      <div className="flex items-center justify-between px-3 h-7 border-b border-white/10 text-[11px] shrink-0">
        <div className="flex items-center gap-2 font-mono-tabular">
          <Terminal size={12} className="text-blue-400" />
          <span>Terminal</span>
          <span className="text-white/45">·</span>
          <span className="text-white/65 truncate">{cwd}</span>
        </div>
        <button
          type="button"
          onClick={onClose}
          className="p-0.5 rounded hover:bg-white/10 text-white/60 hover:text-white cursor-pointer"
          aria-label="Close terminal"
        >
          <X size={12} />
        </button>
      </div>

      <div
        className="flex-1 overflow-y-auto fm-scroll px-3 py-2 font-mono-tabular text-[11.5px] leading-relaxed"
        onClick={() => inputRef.current?.focus()}
      >
        {lines.map((l) => (
          <pre
            key={l.id}
            className={`whitespace-pre-wrap break-words m-0 ${
              l.tone === 'cmd'
                ? 'text-blue-300'
                : l.tone === 'err'
                ? 'text-rose-400'
                : 'text-[#d4dce6]'
            }`}
          >
            {l.text}
          </pre>
        ))}

        <form
          onSubmit={(e) => {
            e.preventDefault();
            const val = input;
            setInput('');
            runCommand(val);
          }}
          className="flex items-center gap-1.5 mt-1"
        >
          <span className="text-emerald-400 shrink-0">
            user@workstation:{cwd.replace('/home/user', '~')}$
          </span>
          <input
            ref={inputRef}
            type="text"
            value={input}
            onChange={(e) => setInput(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'ArrowUp' && cmdHistory.length > 0) {
                e.preventDefault();
                const next = Math.min(cmdHistory.length - 1, histIdx + 1);
                setHistIdx(next);
                setInput(cmdHistory[next]);
              } else if (e.key === 'ArrowDown') {
                e.preventDefault();
                if (histIdx <= 0) {
                  setHistIdx(-1);
                  setInput('');
                } else {
                  const next = histIdx - 1;
                  setHistIdx(next);
                  setInput(cmdHistory[next]);
                }
              }
            }}
            className="flex-1 bg-transparent outline-none text-[#eef2f6] font-mono-tabular"
            autoComplete="off"
            spellCheck={false}
            aria-label="Terminal command input"
          />
        </form>
        <div ref={bottomRef} />
      </div>
    </div>
  );
};
