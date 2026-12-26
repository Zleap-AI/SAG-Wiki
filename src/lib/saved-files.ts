import type {ToolCallRecord} from './types';

type Change={before:string;after:string};
export type SavedFile={path:string;created:boolean;changes:Change[]};

export function savedFiles(calls:ToolCallRecord[]){
 const files=new Map<string,SavedFile>();
 for(const call of calls){
  if(call.server_name!=='SAG Wiki'||!['write','edit','fetch','download'].includes(call.tool_name??'')||call.is_error||call.skipped||call.denied)continue;
  const result=call.result as {isError?:boolean;saved_path?:string;changes?:Change[];content?:{text?:string}[]}|undefined;
  if(result?.isError!==false)continue;
  // Older conversations only stored the local tool's success message.
  const text=result.content?.[0]?.text;
  const path=result.saved_path??(call.tool_name!=='fetch'&&typeof text==='string'&&text.startsWith('已保存 ')?text.slice(4):'');
  if(typeof path!=='string'||!/^(?:\/|[A-Za-z]:[\\/]|\\\\)/.test(path))continue;
  const file=files.get(path)??{path,created:call.tool_name!=='edit',changes:[]};
  if(result.changes)file.changes.push(...result.changes);
  files.set(path,file);
 }
 return [...files.values()];
}
