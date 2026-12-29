import {writable} from 'svelte/store';
import {api} from './api';
import {web} from './web-connection';
import {inside} from './domain';
// A macOS or Windows binding may use a different case, Unicode form or extended path prefix.
export function publicationPath(value:string){
 return value.replace(/^\\\\\?\\/,'').replaceAll('\\','/').normalize('NFC').toLowerCase();
}
export function publicationFolders(path:string,rows:SyncRow[]){
 const root=publicationPath(path);
 return rows.filter((s):s is SyncRow&{path:string}=>!s.archived&&!!s.path&&
  (inside(root,publicationPath(s.path))||inside(publicationPath(s.path),root)));
}
export type Direction='one'|'two';
export type Space={sid:string;name:string;path:string|null;manager:boolean;mode:Direction};
export type Review={paths:string[];outgoing:string[];token:string;incoming:boolean;uncertain:boolean};
export type Inspection={files:number;bytes:number;skipped:{path:string;reason:string}[];references:Record<string,string[]>;cloud:boolean};
export type Report=Pick<Inspection,'skipped'|'references'>&{sent:number;received:number;review:Review|null};
export type Progress={sid:string;stage:string;path:string;done:number;total:number};
export type Plan={manual:boolean;paused:boolean;queue:string[];waiting:boolean;error:string|null;last:number|null;next:number|null;report:Report|null;recovery_due:boolean};
export type SyncRow=Space&{files:number;bytes:number;conflicts:number;plan:Plan;progress?:Progress;archived?:boolean;missing?:boolean};
export const spaces=writable<SyncRow[]>([]);
export const syncNotice=writable('');
export function syncRequest<T=void>(op:string,params:Record<string,unknown>={}){
 if(web)throw Error('desktop_only');
 return api<T>('folder_sync',{request:{op,...params}});
}
let generation=0;
export async function refreshSpaces(){
 const id=++generation;
 const rows=await syncRequest<SyncRow[]>('list');
 if(id===generation)spaces.set(rows);
}
export async function syncNow(sid:string){
 try{return await syncRequest<Report>('sync',{sid})}
 catch(e){
  // A pause or an existing transfer is reflected in the refreshed row.
  const reason=e instanceof Error?e.message:String(e);
  if(reason!=='paused'&&reason!=='already_running')throw e;
 }finally{await refreshSpaces()}
}
export function beginSync(sid:string){
 void syncNow(sid).catch(e=>syncNotice.set(syncError(e)));
}
export function syncError(error:unknown,joining=false):string{
 const key=error instanceof Error?error.message:String(error);
 if(joining&&['access_required','invalid_invite','invalid_proof'].includes(key))return '链接或授权码无效、已过期或已使用，请向创建者索取新码。';
 return ({
  access_required:'本机已无访问权限，请联系创建者。',
  relay_offline:'无法连接同步服务，请检查网络后重试。',
  device_limit:'设备数量已达上限，请先移除旧设备。',
  directory_readonly:'此目录无法写入，请重新选择保存位置。',
  folder_unavailable:'目录不可用，请重新定位文件夹。',
  published_overlap:'此目录与已发布网站重叠，请先调整发布范围。',
  overlap:'同步文件夹不能重复或相互包含。',
  unsaved_draft:'文件有未保存的草稿，请先保存后重试。',
  key_store_unavailable:'无法读取旧版同步密钥，请检查系统钥匙串权限。',
  local_key_unavailable:'本机同步密钥不可用，请检查文件权限或恢复原密钥文件。',
  revision_conflict:'共享文件已有更新，请同步后重新核对。',
  already_running:'正在同步',
  upload_budget:'今日上传已达 1 GB，UTC 00:00 后可继续。',
  download_budget:'今日下载已达 1 GB，UTC 00:00 后可继续。',
  space_quota:'空间已满，请将文件总量减至 100 MB 以内。',
  file_quota:'最多同步 10,000 个文件，请减少文件数量。',
  directory_quota:'最多同步 10,000 个目录，请减少目录数量。',
  metadata_quota:'文件变更记录已满，请等待旧删除记录清理。',
  staging_quota:'待提交的文件过多，请在 24 小时后重试。',
  invitation_quota:'请先作废未使用的授权码。',
  rate_limited:'操作过于频繁，请稍后重试。',
  image_limit:'图片超过 20 MB',
  markdown_limit:'文档超过 5 MB',
  invalid_image:'图片损坏或格式与扩展名不符',
  invalid_markdown:'文档含空字符或未使用 UTF-8 编码',
  invalid_path:'文件路径不受支持',
  unsupported_file:'不支持此文件类型',
  missing_image:'找不到配图',
  excluded:'已排除的文件或链接',
  invalid_folder:'请选择有效的本机文件夹。',
  wrong_folder:'所选目录与原文件夹不符，请选择原文件夹。',
  name_collision:'存在同名文件，请改名后重试。',
  already_joined:'本机已加入此同步，请到同步设置查看。',
  not_bound:'请先选择保存位置。',
  not_joined:'本机尚未加入此同步。',
  outside_required:'请选择同步文件夹以外的位置。',
  bad_recovery:'恢复凭据或口令不正确。',
  outdated_recovery:'此恢复凭据已过期，请使用最新凭据。',
  owner_required:'仅创建者可以执行此操作。',
  manager_cannot_leave:'创建者只能关闭同步。',
  read_only:'本机仅可接收文件。',
  acl_changed:'设备列表已更新，请重新核对。',
  review_changed:'清单已变化，请重新核对。',
  rotation_pending:'等待创建者上线更新密钥。',
  key_changed:'密钥有更新，请重新同步。',
  key_rollback:'密钥版本过旧，已停止同步。',
  invalid_proof:'身份或文件校验失败，已停止同步。',
  invalid_copy:'本机副本校验失败，已停止同步。',
  local_changed:'本机文件已变化，请重新同步。',
  snapshot_changed:'共享文件已有更新，请同步后重新核对。',
  object_changed:'共享文件已有更新，请同步后重新核对。',
  parent_missing:'上级目录已变化，请重新同步。',
  history_missing:'本机已无此历史版本。',
  still_authorized:'本机仍有权限，请从管理同步中退出。',
  relay_response:'中转服务响应异常，请重试。',
  sync_version:'同步协议不兼容，请更新客户端。',
  invalid_input:'请检查输入内容后重试。',
  trash_failed:'无法移入系统回收站，原件已保留。',
  paused:'已暂停',
  random_unavailable:'系统无法生成安全密钥。',
  encrypt_failed:'文件加密失败，已停止同步。',
  invalid_extension:'请选择正确的文件扩展名。',
  weak_password:'请使用更长的恢复口令。',
 } as Record<string,string>)[key]??key;
}


export type Member={device:string;manager:boolean;note:string;seen:number};
export type Invite={iid:string;expires:number;note:string};
export type Status={manager:boolean;devices:Member[];invites:Invite[];bytes:number;files:number;pending:boolean;epoch:number};
export function syncSize(n:number){
 if(n<1000)return n+' B';
 if(n<1000000)return +(n/1000).toFixed(1)+' KB';
 return +(n/1000000).toFixed(2)+' MB';
}
export function syncLabel(row:SyncRow){
 if(row.archived)return '已解绑';
 if(!row.path)return '待选择保存位置';
 const p=row.plan;
 if(p.error==='access_required')return '授权已失效';
 if(row.missing)return '目录不可用';
 if(p.paused)return '已暂停';
 if(row.progress)return ({scan:'正在检查文件…',download:'正在接收',upload:'正在上传',delete:'正在同步删除',commit:'正在提交'} as Record<string,string>)[row.progress.stage]||'正在同步';
 if(p.report?.review)return '等待确认';
 if(p.error)return '同步失败';
 if(row.conflicts)return '存在冲突';
 if(p.waiting||!p.last)return '待同步';
 if(p.report?.skipped?.length)return '部分文件已跳过';
 return '已同步';
}
