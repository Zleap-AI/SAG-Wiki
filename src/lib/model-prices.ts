import {readable} from 'svelte/store';
import type {TrialEstimate} from './scheduled-tasks';

type Rate=Record<string,unknown>;
export type PriceList=Record<string,Rate>;
const url='https://sag.wiki/model_prices_and_context_window.json';
const cacheKey='sag.model-prices';
const hour=60*60*1000;

function validPrices(data:unknown):data is PriceList{
 return !!data&&typeof data==='object'&&!Array.isArray(data)&&Object.values(data).some(rate=>
  rate&&unitPrice(rate,'input',0)!==null&&unitPrice(rate,'output',0)!==null);
}

// Only subscribed while cost estimates are enabled. Keep the last usable rates
// visible during a refresh, including the first refresh after a restart.
export const modelPrices=readable<PriceList>({},set=>{
 let remaining=0;
 try{
  const raw=localStorage.getItem(cacheKey);
  if(raw){
   const {updatedAt,prices}=JSON.parse(raw);
   if(!validPrices(prices)||!Number.isFinite(updatedAt))throw Error('Invalid cached model prices');
   set(prices);
   remaining=hour-(Date.now()-updatedAt);
  }
 }catch(error){console.warn('Cannot read cached model prices',error)}

 let timer:ReturnType<typeof setTimeout>;
 let request:AbortController;
 async function refresh(){
  request=new AbortController();
  const timeout=setTimeout(()=>request.abort(new Error('Model prices request timed out')),8000);
  try{
   const response=await fetch(url,{credentials:'omit',referrerPolicy:'no-referrer',redirect:'error',signal:request.signal});
   if(!response.ok)throw Error('HTTP '+response.status);
   const prices=await response.json();
   if(!validPrices(prices))throw Error('Invalid model prices');
   if(request.signal.aborted)return;
   set(prices);
   try{localStorage.setItem(cacheKey,JSON.stringify({prices,updatedAt:Date.now()}))}
   catch(error){console.warn('Cannot save model prices',error)}
  }catch(error){
   if(!stopped)console.warn('Model prices unavailable',error);
  }finally{
   clearTimeout(timeout);
   if(!stopped)timer=setTimeout(refresh,hour);
  }
 }
 let stopped=false;
 if(remaining>0&&remaining<=hour)timer=setTimeout(refresh,remaining);
 else void refresh();
 return ()=>{stopped=true;clearTimeout(timer);request?.abort()};
});

function rateFor(prices:PriceList,model:string){
 const seen=new Set<string>();
 while(Object.hasOwn(prices,model)&&!seen.has(model)){
  seen.add(model);
  const rate=prices[model];
  if(!rate||typeof rate!=='object')return;
  if(typeof rate.alias_of!=='string')return rate;
  model=rate.alias_of;
 }
}

function unitPrice(rate:Rate,side:'input'|'output',input:number){
 const key=side+'_cost_per_token';
 let price=rate[key],threshold=0;
 for(const field of Object.keys(rate)){
  if(!field.startsWith(key+'_above_'))continue;
  const match=field.match(/_above_(\d+)k_tokens$/);
  if(!match)continue;
  const limit=Number(match[1])*1000;
  if(input>limit&&limit>threshold){
   threshold=limit;
   price=rate[field];
  }
 }
 return typeof price==='number'&&Number.isFinite(price)&&price>=0?price:null;
}

export function requestCost(prices:PriceList,model:string,input:number,output:number){
 const rate=rateFor(prices,model);
 if(!rate)return null;
 const read=unitPrice(rate,'input',input),write=unitPrice(rate,'output',input);
 if(read===null||write===null||(!read&&!write))return null;
 const cost=input*read+output*write;
 return Number.isFinite(cost)&&cost>0?cost:null;
}

export function trialCost(prices:PriceList,trial:TrialEstimate){
 const {model,request_inputs,output_tokens}=trial;
 let total=0;
 for(const [index,tokens] of request_inputs.entries()){
  // Each initial summary becomes part of the final prompt. Its length is unknown.
  const summaryInput=index===request_inputs.length-1?index*output_tokens:0;
  const amount=requestCost(prices,model,tokens+summaryInput,output_tokens);
  if(amount===null)return null;
  total+=amount;
 }
 return total;
}

export function dollars(amount:number){
 if(amount<0.000001)return '< $0.000001';
 return '$'+amount.toLocaleString('en-US',{minimumFractionDigits:2,maximumFractionDigits:amount<0.001?6:4});
}
