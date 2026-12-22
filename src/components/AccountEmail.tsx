import type { Account } from "../api/rclone";

interface Props {
  account: Account;
  /** Shows the whole address, over two lines if need be. */
  wrap?: boolean;
}

/** The account behind a drive, under whatever the drive is called here. */
export function AccountEmail({ account, wrap = false }: Props) {
  if (account.members.length > 0) {
    return <span className="account-email">{account.members.length} drives as one</span>;
  }
  if (!account.email) return null;
  const at = account.email.lastIndexOf("@");
  return (
    <span className="account-email" title={`Signed in as ${account.email}`}>
      {wrap ? (
        <>
          {account.email.slice(0, at)}
          <wbr />
          {account.email.slice(at)}
        </>
      ) : (
        account.email
      )}
    </span>
  );
}
