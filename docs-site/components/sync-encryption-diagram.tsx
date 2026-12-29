import { ArrowRight, Laptop, LockKeyhole, Monitor, Server } from 'lucide-react';

export function SyncEncryptionDiagram({ lang }: { lang: 'zh' | 'en' }) {
  const zh = lang === 'zh';
  const name = zh ? '周报.md' : 'Report.md';
  const line = zh ? '周五交稿' : 'Due Friday';
  const steps = [
    { icon: Monitor, label: zh ? '公司电脑' : 'Work computer', action: zh ? '发送前加密' : 'Encrypt before upload' },
    { icon: Server, label: zh ? '同步服务器' : 'Sync server', action: zh ? '保存并转发密文' : 'Store and relay encrypted data' },
    { icon: Laptop, label: zh ? '家用电脑' : 'Home computer', action: zh ? '接收后解密' : 'Decrypt after download' },
  ];
  return (
    <figure className="sag-diagram not-prose">
      <div className="sag-retrieval-flow">
        {steps.map(({ icon: Icon, label, action }, i) => (
          <div key={label} className={`sag-flow-step sag-flow-step-${i}`}>
            <div className="sag-flow-label"><Icon size={17} aria-hidden="true" />{label}</div>
            {i === 1 ? (
              <strong className="flex items-center gap-1.5 text-fd-primary">
                <LockKeyhole size={16} aria-hidden="true" />{zh ? '密文' : 'Encrypted'}
              </strong>
            ) : <strong>{name}</strong>}
            <p>{i === 1 ? (zh ? '无法读取原文' : 'Contents unreadable') : line}</p>
            {i < steps.length - 1 && <ArrowRight className="sag-step-arrow" size={18} aria-hidden="true" />}
            <div className="mt-3 border-t border-fd-border pt-2 text-xs">{action}</div>
          </div>
        ))}
      </div>
      <figcaption>{zh ? '双向同步时，在家修改周报，发回公司的过程也一样。' : 'With two-way sync, edits you make at home follow the same steps in reverse.'}</figcaption>
    </figure>
  );
}
