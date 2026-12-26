/** A picture as it may go to a cloud AI: smaller, and drawn again, so that nothing about place, time or camera is left in it. */
export type Small={name:string;data:string;width:number;height:number};
export const SIDE=1568;
/** The size that fits, never larger than the picture is. */
export function fitted(width:number,height:number,side=SIDE):[number,number]{
 const f=Math.min(1,side/Math.max(width,height,1));
 return [Math.max(1,Math.min(side,Math.round(width*f))),Math.max(1,Math.min(side,Math.round(height*f)))];
}
export async function smaller(url:string,name:string):Promise<Small|null>{
 const img=new Image();img.src=url;
 try{await img.decode()}catch{return null}
 if(!img.naturalWidth||!img.naturalHeight)return null;
 const [width,height]=fitted(img.naturalWidth,img.naturalHeight),c=document.createElement('canvas');
 c.width=width;c.height=height;
 const g=c.getContext('2d');if(!g)return null;
 // See-through parts would turn black.
 g.fillStyle='#fff';g.fillRect(0,0,width,height);g.drawImage(img,0,0,width,height);
 const out=c.toDataURL('image/jpeg',.86);
 return out.startsWith('data:image/jpeg;base64,')?{name,data:out.slice(23),width,height}:null;
}
