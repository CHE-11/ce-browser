import { useEffect, useState } from "react";
import { CircleUser, VenetianMask } from "lucide-react";
import type { BrowserProfile } from "@type/browser";
import { IconButton } from "@/components/IconButton";
import { listProfiles, onProfilesChanged, openPopup } from "@/lib/browser-client";

/** Current profile, shown just left of the settings button. Guest is marked so the window is obvious. */
export function ProfileSwitcherButton() {
  const [profile, setProfile] = useState<BrowserProfile | null>(null);

  useEffect(() => {
    let disposed = false;
    const apply = (profiles: BrowserProfile[]) => {
      if (!disposed) {
        setProfile(profiles.find((item) => item.current) ?? null);
      }
    };
    void listProfiles().then(apply).catch(() => undefined);
    const listen = onProfilesChanged(apply);
    return () => {
      disposed = true;
      void listen.then((stop) => stop());
    };
  }, []);

  const guest = profile?.ephemeral === true;
  const name = guest ? "Guest" : profile?.name || "Profile";

  return (
    <IconButton
      id="address-profile"
      label={guest ? "Guest, private window" : `Switch profile, ${name}`}
      aria-haspopup="menu"
      className={guest ? "h-8 w-auto gap-1.5 bg-violet-500/15 px-2.5 text-violet-100 hover:bg-violet-500/25 hover:text-violet-50" : undefined}
      onClick={(event) => void openPopup("profile-switcher", event.currentTarget)}
    >
      {guest ? (
        <VenetianMask id="address-profile-icon" aria-hidden />
      ) : profile?.icon ? (
        <img id="address-profile-icon" src={profile.icon} alt="" className="size-5 rounded-md user-select-none" />
      ) : (
        <CircleUser id="address-profile-icon" aria-hidden />
      )}
      {guest ? (
        <span id="address-profile-name" className="text-xs font-medium">
          Guest
        </span>
      ) : null}
    </IconButton>
  );
}
