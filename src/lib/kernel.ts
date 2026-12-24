/**
 * CEOBuddy 内核桥前端封装：调用 Tauri 命令 kernel_chat / kernel_status，
 * 底层是 sag-desktop 常驻的 ceobuddy.exe serve（pi + jev 完整 agent 闭环）。
 */
import {api} from './api';

export type KernelReply = {
 ok: boolean;
 response: string;
 warning?: string | null;
 error?: string | null;
};

export type KernelStatus = {
 available: boolean;
 exe: string;
 work_dir: string;
 running: boolean;
 error?: string | null;
};

export const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

/** 与内核进行一次串行对话（单次 150s 超时由后端兜底）。 */
export function kernelChat(text: string): Promise<KernelReply> {
 return api<KernelReply>('kernel_chat', {text});
}

/** 查询内核可执行文件与常驻会话状态；非 Tauri 环境返回 null。 */
export async function kernelStatus(): Promise<KernelStatus | null> {
 if (!inTauri) return null;
 try {
  return await api<KernelStatus>('kernel_status');
 } catch (error) {
  console.warn('内核状态查询失败：', error);
  return null;
 }
}
