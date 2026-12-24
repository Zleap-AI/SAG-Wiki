/**
 * IM 三端接入面板前端封装（波次三十六）。
 *
 * 后端为 Tauri 命令 im_channels_*（sag-desktop `im_channels` 模块）：
 * 配置写入内核 data/channels.json，接收进程由桌面端托管并经事件推送消息。
 */
import {listen} from '@tauri-apps/api/event';
import {api} from './api';

export type ImChannelId = 'feishu' | 'wecom' | 'dingtalk';

export interface ImChannelDescribe {
  configured: boolean;
  receive: 'long-connection' | 'callback' | 'missing';
  [field: string]: unknown;
}

export interface ImChannelsStatus {
  configFile: string;
  fileError: string | null;
  describe: Record<ImChannelId, ImChannelDescribe>;
  env: Record<'feishu' | 'wecom' | 'dingtalk', boolean>;
  running: ImChannelId[];
}

export interface ImMessageEvent {
  channel: string;
  conversationId: string;
  senderId: string;
  text: string;
  at: number;
  messageId: string | null;
  chatType: string | null;
  ts: number;
}

export interface ImReceiverStatusEvent {
  channel: ImChannelId;
  ok: boolean;
  listening: boolean;
  mode?: string | null;
  url?: string | null;
  error?: string | null;
  hint?: string | null;
}

/** 读取三端配置状态与正在运行的接收进程 */
export function imChannelsStatus(): Promise<ImChannelsStatus> {
  return api<ImChannelsStatus>('im_channels_status');
}

/** 保存单端配置（整端替换；空字段视为清除），返回脱敏视图 */
export function imChannelSave(
  channel: ImChannelId,
  config: Record<string, string>
): Promise<{saved: string; describe: Record<ImChannelId, ImChannelDescribe>}> {
  return api('im_channel_save', {channel, config});
}

/** 启动接收（飞书长连接 / 企微·钉钉加密回调） */
export function imChannelStart(channel: ImChannelId): Promise<{started: string}> {
  return api('im_channel_start', {channel});
}

/** 停止接收；未运行时返回 wasRunning=false（幂等） */
export function imChannelStop(channel: ImChannelId): Promise<{stopped: string; wasRunning: boolean}> {
  return api('im_channel_stop', {channel});
}

/** 订阅 IM 入站消息事件（返回退订函数） */
export async function onImMessage(handler: (message: ImMessageEvent) => void): Promise<() => void> {
  return listen<ImMessageEvent>('ceobuddy://im-message', (event) => handler(event.payload));
}

/** 订阅接收进程生命周期事件（listening / error / exited） */
export async function onImReceiverStatus(
  handler: (status: ImReceiverStatusEvent) => void
): Promise<() => void> {
  return listen<ImReceiverStatusEvent>('ceobuddy://im-receiver-status', (event) => handler(event.payload));
}
