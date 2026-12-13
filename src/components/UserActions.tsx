import { useCallback, useMemo, useState, type FormEvent } from "react";
import { Ellipsis, KeyRound, Link2, Trash2, UserCheck, UserMinus } from "lucide-react";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "nakomponents";
import type { UserChange } from "../api.ts";
import { useManageUser } from "../hooks/useAuth.ts";
import type { ProvisionedUser } from "../types.ts";
import { SetupLink } from "./InviteUserDialog.tsx";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "./ui/dialog.tsx";
import { Input } from "./ui/input.tsx";

type Action = UserChange["action"];

const actions = {
  password: { label: "Change password", description: "This signs them out on all devices and cancels any reset link." },
  reset: { label: "Create reset link", description: "The new link replaces any previous reset link. Their password stays the same until they use it." },
  deactivate: { label: "Deactivate account", description: "This signs them out and blocks access. They’ll keep their history and settings. You can reactivate them anytime." },
  reactivate: { label: "Reactivate account", description: "They can sign in again with their existing password. Their history and settings will be available." },
  delete: { label: "Delete account", description: "This permanently deletes their account, watch history and settings. Shared media stays in the library. This can’t be undone." },
};

function AccountDialog({ user, action, onClose }: {
  readonly user: ProvisionedUser;
  readonly action: Action;
  readonly onClose: () => void;
}): React.JSX.Element {
  const change = useManageUser();
  const handleSubmit = useCallback((event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const password = new FormData(event.currentTarget).get("password");
    const payload = typeof password === "string" ? { id: user.id, action, password } : { id: user.id, action };
    change.mutate(payload, { onSuccess: (token) => {
      if (token === null) {
        onClose();
      }
    } });
  }, [action, change, onClose, user.id]);
  const invite = useMemo(() => typeof change.data === "string"
    ? { username: user.username, setupToken: change.data, reset: true } : null, [change.data, user.username]);
  if (invite !== null) {
    return <SetupLink invite={invite} onDone={onClose} />;
  }
  const { label, description } = actions[action];
  return (
    <form className="grid gap-5" onSubmit={handleSubmit}>
      <DialogHeader>
        <DialogTitle className="break-words pr-8">{label} for {user.username}?</DialogTitle>
        <DialogDescription>{description}</DialogDescription>
      </DialogHeader>
      {action === "password" && (
        <label htmlFor="new-password" className="text-sm font-medium">
          New password
          <Input id="new-password" className="mt-2" type="password" name="password" required minLength={15} maxLength={256} autoComplete="new-password" placeholder="At least 15 characters" />
        </label>
      )}
      {change.isError && <p className="text-sm text-destructive">{change.error.message}</p>}
      <div className="flex justify-end gap-2">
        <button type="button" onClick={onClose} className="h-10 rounded-lg px-4 text-sm font-medium text-muted-foreground hover:bg-accent">Cancel</button>
        <button type="submit" disabled={change.isPending} className={`min-h-10 rounded-lg px-4 text-sm font-semibold disabled:opacity-50 ${action === "delete" ? "bg-red-700 text-white hover:bg-red-800" : "bg-foreground text-background"}`}>
          {change.isPending ? "Saving…" : label}
        </button>
      </div>
    </form>
  );
}

export function UserActions({ user }: { readonly user: ProvisionedUser }): React.JSX.Element {
  const [action, setAction] = useState<Action | null>(null);
  const handleClose = useCallback(() => setAction(null), []);
  const handlePassword = useCallback(() => setAction("password"), []);
  const handleReset = useCallback(() => setAction("reset"), []);
  const handleStatus = useCallback(() => setAction(user.deactivated ? "reactivate" : "deactivate"), [user.deactivated]);
  const handleDelete = useCallback(() => setAction("delete"), []);
  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger aria-label={`Manage ${user.username}`} className="flex size-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground hover:bg-accent hover:text-foreground data-[state=open]:bg-accent">
          <Ellipsis className="size-5" />
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" className="w-52 rounded-xl p-1.5 [&_[role=menuitem]]:h-10 [&_[role=menuitem]]:rounded-lg">
          {!user.deactivated && (
            <>
              <DropdownMenuItem onSelect={handlePassword}><KeyRound />Change password</DropdownMenuItem>
              <DropdownMenuItem onSelect={handleReset}><Link2 />Password reset link</DropdownMenuItem>
              <DropdownMenuSeparator />
            </>
          )}
          <DropdownMenuItem onSelect={handleStatus}>
            {user.deactivated ? <UserCheck /> : <UserMinus />}
            {user.deactivated ? "Reactivate account" : "Deactivate account"}
          </DropdownMenuItem>
          <DropdownMenuItem variant="destructive" onSelect={handleDelete}><Trash2 />Delete account</DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      {action !== null && (
        <Dialog open onOpenChange={handleClose}>
          <DialogContent className="sm:max-w-md">
            <AccountDialog user={user} action={action} onClose={handleClose} />
          </DialogContent>
        </Dialog>
      )}
    </>
  );
}
