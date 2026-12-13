import { useCallback, useState, type ChangeEvent, type FormEvent } from "react";
import { Check, Copy } from "lucide-react";
import type { ProvisionedUser } from "../types.ts";
import { setupLink, type SetupInvite } from "../lib/setupInvite.ts";
import { useProvisionUser, useReplaceInvite } from "../hooks/useAuth.ts";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "./ui/dialog.tsx";
import { Input } from "./ui/input.tsx";

const primaryButton = "inline-flex h-10 items-center justify-center gap-2 rounded-lg bg-foreground px-4 text-sm font-semibold text-background hover:bg-foreground/90 disabled:bg-muted disabled:text-muted-foreground";

export function SetupLink({ invite, onDone, origin }: {
  readonly invite: SetupInvite;
  readonly onDone: () => void;
  readonly origin?: string;
}): React.JSX.Element {
  const link = setupLink(invite, origin);
  const [copy, setCopy] = useState<"copied" | "failed" | "idle">("idle");
  const handleCopy = useCallback(async () => {
    try {
      await navigator.clipboard.writeText(link);
      setCopy("copied");
    } catch {
      setCopy("failed");
    }
  }, [link]);
  return (
    <>
      <DialogHeader>
        <DialogTitle className="break-words pr-8">{invite.reset ? "Password reset link" : "Setup link"} for {invite.username}</DialogTitle>
        <DialogDescription>Share this link privately. {invite.reset ? "It works once and expires in an hour." : "It works once and won’t be shown again."}</DialogDescription>
      </DialogHeader>
      <Input value={link} readOnly aria-label="One-time link" className="select-all font-mono" />
      {copy === "failed" && <p className="text-sm text-destructive">Copy failed. Select the link and copy it manually.</p>}
      <div className="flex justify-end gap-2">
        <button type="button" onClick={onDone} className="h-10 rounded-lg px-4 text-sm font-medium text-muted-foreground hover:bg-accent hover:text-foreground">Done</button>
        <button type="button" onClick={handleCopy} className={primaryButton}>
          {copy === "copied" ? <Check className="size-4" /> : <Copy className="size-4" />}
          {copy === "copied" ? "Copied" : "Copy link"}
        </button>
      </div>
    </>
  );
}

function InviteForm({ onInvited }: { readonly onInvited: (invite: SetupInvite) => void }): React.JSX.Element {
  const [username, setUsername] = useState("");
  const [isAdmin, setIsAdmin] = useState(false);
  const provision = useProvisionUser();
  const handleUsername = useCallback((event: ChangeEvent<HTMLInputElement>) => setUsername(event.target.value), []);
  const handleAdmin = useCallback((event: ChangeEvent<HTMLInputElement>) => setIsAdmin(event.target.checked), []);
  const handleSubmit = useCallback((event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const name = username.trim();
    provision.mutate({ username: name, isAdmin }, { onSuccess: (setupToken) => onInvited({ username: name, setupToken }) });
  }, [isAdmin, onInvited, provision, username]);
  return (
    <form onSubmit={handleSubmit} className="grid gap-4">
      <DialogHeader>
        <DialogTitle className="break-words pr-8">Invite user</DialogTitle>
        <DialogDescription>You’ll get a one-time link to share so they can set their password.</DialogDescription>
      </DialogHeader>
      <label htmlFor="invite-username" className="text-sm font-medium">
        Username
        <Input id="invite-username" value={username} onChange={handleUsername} minLength={2} maxLength={32} autoComplete="off" required className="mt-2" />
      </label>
      <label className="flex items-center gap-2.5 text-sm">
        <input type="checkbox" checked={isAdmin} onChange={handleAdmin} className="size-4 accent-primary" />
        Admin access
      </label>
      {provision.error !== null && <p className="select-text text-sm text-destructive">{provision.error.message}</p>}
      <div className="flex justify-end">
        <button type="submit" disabled={username.trim().length < 2 || provision.isPending} className={primaryButton}>
          {provision.isPending ? "Creating…" : "Create link"}
        </button>
      </div>
    </form>
  );
}

function ReplaceInvite({ user, onInvited, onClose }: {
  readonly user: ProvisionedUser;
  readonly onInvited: (invite: SetupInvite) => void;
  readonly onClose: () => void;
}): React.JSX.Element {
  const replace = useReplaceInvite();
  const handleReplace = useCallback(() => {
    replace.mutate(user.id, { onSuccess: (setupToken) => onInvited({ username: user.username, setupToken }) });
  }, [onInvited, replace, user]);
  return (
    <>
      <DialogHeader>
        <DialogTitle className="break-words pr-8">New link for {user.username}?</DialogTitle>
        <DialogDescription>The previous setup link or code will stop working immediately.</DialogDescription>
      </DialogHeader>
      {replace.error !== null && <p className="text-sm text-destructive">{replace.error.message}</p>}
      <div className="flex justify-end gap-2">
        <button type="button" onClick={onClose} className="h-10 rounded-lg px-4 text-sm font-medium text-muted-foreground hover:bg-accent hover:text-foreground">Cancel</button>
        <button type="button" onClick={handleReplace} disabled={replace.isPending} className={primaryButton}>Replace link</button>
      </div>
    </>
  );
}

export function InviteUserDialog({ onClose, user }: {
  readonly onClose: () => void;
  readonly user?: ProvisionedUser;
}): React.JSX.Element {
  const [invite, setInvite] = useState<SetupInvite | null>(null);
  const handleInvited = setInvite;
  const handleOpenChange = useCallback((open: boolean) => {
    if (!open) {
      onClose();
    }
  }, [onClose]);
  return (
    <Dialog open onOpenChange={handleOpenChange}>
      <DialogContent className="sm:max-w-md">
        {invite !== null && <SetupLink invite={invite} onDone={onClose} />}
        {invite === null && user === undefined && <InviteForm onInvited={handleInvited} />}
        {invite === null && user !== undefined && <ReplaceInvite user={user} onInvited={handleInvited} onClose={onClose} />}
      </DialogContent>
    </Dialog>
  );
}
