import { Fragment } from "react";

/** A path that wraps after a separator instead of in the middle of a folder name. */
export function PathText({ path }: { path: string }) {
  return path.split(/(?<=.[\\/])/).map((part, index) => (
    <Fragment key={index}>
      {index > 0 && <wbr />}
      {part}
    </Fragment>
  ));
}
