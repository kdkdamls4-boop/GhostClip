import type { LucideIcon } from "lucide-react";

interface ToggleSwitchProps {
  checked: boolean;
  onChange: () => void;
  label: string;
  description?: string;
  icon?: LucideIcon;
  disabled?: boolean;
  nested?: boolean;
}

export function ToggleSwitch({
  checked,
  onChange,
  label,
  description,
  icon: Icon,
  disabled = false,
  nested = false,
}: ToggleSwitchProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      disabled={disabled}
      data-liquid="card"
      onClick={onChange}
      className={`${
        nested ? "gc-surface-nested" : "gc-surface-card"
      } gc-liquid w-full text-left rounded-2xl px-3.5 py-2.5 flex items-center justify-between gap-3 ${
        disabled
          ? "opacity-40 cursor-not-allowed"
          : checked
            ? "opacity-100 cursor-pointer hover:border-white/[0.20]"
            : "opacity-65 hover:opacity-90 cursor-pointer hover:border-white/[0.20]"
      }`}
    >
      <div className="relative z-10 flex items-center gap-3 min-w-0">
        {Icon && (
          <div className="gc-liquid-icon shrink-0">
            <div
              className={`relative w-8 h-8 rounded-xl border flex items-center justify-center transition-colors duration-200 ${
                checked
                  ? "bg-[#38BDF8]/12 border-[#38BDF8]/30 text-[#7DD3FC]"
                  : "bg-black/40 border-white/[0.09] text-[#71717A]"
              }`}
            >
              <Icon className="w-3.5 h-3.5" strokeWidth={1.85} />
              <span
                className={`absolute -top-0.5 -right-0.5 w-2 h-2 rounded-full transition-colors duration-200 ${
                  checked
                    ? "bg-[#38BDF8] shadow-[0_0_8px_#38BDF8]"
                    : "bg-[#3F3F46]"
                }`}
              />
            </div>
          </div>
        )}
        <div className="min-w-0">
          <div className="text-xs font-semibold text-[#FFFFFF] truncate">
            {label}
          </div>
          {description && (
            <div className="text-[11px] text-[#94A3B8] mt-0.5 line-clamp-1">
              {description}
            </div>
          )}
        </div>
      </div>

      <span
        className={`gc-liquid-thumb relative z-10 inline-flex h-5 w-9 shrink-0 items-center justify-start rounded-full px-[3px] transition-colors duration-200 ${
          checked ? "bg-[#38BDF8]" : "bg-white/[0.14]"
        }`}
      >
        <span
          className={`inline-block h-3.5 w-3.5 rounded-full bg-[#FFFFFF] shadow transition-transform duration-200 ease-[cubic-bezier(0.34,1.56,0.64,1)] ${
            checked ? "translate-x-4" : "translate-x-0"
          }`}
        />
      </span>
    </button>
  );
}
