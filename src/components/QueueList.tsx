import { useDownloaderStore } from "../store/useDownloaderStore";
import { QueueRow } from "./QueueRow";

export interface QueueListProps {
  isMobile: boolean;
}

export function QueueList({ isMobile }: QueueListProps) {
  const queue = useDownloaderStore((s) => s.queue);

  if (queue.length === 0) {
    return (
      <main className="flex flex-1 items-center justify-center bg-app-bg px-4">
        <p className="text-center text-xs text-ink-secondary">
          Queue is empty. Paste a YouTube link above and press Enter.
        </p>
      </main>
    );
  }

  if (isMobile) {
    return (
      <main className="flex-1 overflow-y-auto bg-app-bg p-3 pb-24">
        <div className="flex flex-col gap-2">
          {queue.map((item) => (
            <QueueRow key={item.id} item={item} isMobile={true} />
          ))}
        </div>
      </main>
    );
  }

  return (
    <main className="flex-1 overflow-y-auto bg-app-bg">
      <table className="w-full table-fixed border-collapse text-left">
        <thead className="sticky top-0 z-10 border-b border-app-border bg-app-surface text-[11px] font-medium uppercase tracking-wider text-ink-secondary">
          <tr>
            <th className="w-[80px] py-2 pl-3 pr-2 font-medium">Preview</th>
            <th className="py-2 px-2 font-medium">Title &amp; Channel</th>
            <th className="w-[76px] py-2 px-2 font-medium">Length</th>
            <th className="w-[156px] py-2 px-2 font-medium">Status</th>
            <th className="w-[148px] py-2 px-2 font-medium">Speed / ETA</th>
            <th className="w-[100px] py-2 pl-2 pr-3 text-right font-medium">
              Actions
            </th>
          </tr>
        </thead>
        <tbody>
          {queue.map((item) => (
            <QueueRow key={item.id} item={item} isMobile={false} />
          ))}
        </tbody>
      </table>
    </main>
  );
}
