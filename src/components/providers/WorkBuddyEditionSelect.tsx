import {useTranslation} from "react-i18next";
import {useState} from "react";
import {useQueryClient} from "@tanstack/react-query";
import {settingsApi} from "@/lib/api/settings";
import {useWorkBuddyEdition} from "@/hooks/useWorkBuddyEdition";
import {toast} from "@/lib/toast";

/** 复用应用设置的同一个地区权威，不建立另一份账号/版本状态。 */
export function WorkBuddyEditionSelect() {
  const {t}=useTranslation();
  const edition=useWorkBuddyEdition(),client=useQueryClient();
  const [saving,setSaving]=useState(false);
  return <label className="flex items-center gap-2 text-xs text-fg-2">
    {t("workbuddyEdition.label", { defaultValue: "WorkBuddy 登录版本" })}
    <select aria-label={t("workbuddyEdition.label", { defaultValue: "WorkBuddy 登录版本" })} value={edition ?? "cn"} disabled={!edition || saving}
      className="h-8 rounded border border-border bg-surface px-2"
      onChange={async event=>{
        const value=event.target.value;
        if(value!=="cn" && value!=="global") return;
        setSaving(true);
        try {
          const settings=await settingsApi.get();
          const next={...settings,workbuddyEdition:value as "cn"|"global"};
          if(!await settingsApi.save(next)) throw Error("版本设置未保存");
          client.setQueryData(["settings"],next);
          await client.invalidateQueries({queryKey:["providers","workbuddy"]});
        } catch(error) {toast.error(error instanceof Error ? error.message : String(error));}
        finally {setSaving(false);}
      }}>
      <option value="cn">{t("workbuddyEdition.cn", { defaultValue: "国内版 WorkBuddy" })}</option>
      <option value="global">{t("workbuddyEdition.global", { defaultValue: "国际版 WorkBuddy AI" })}</option>
    </select>
  </label>;
}
