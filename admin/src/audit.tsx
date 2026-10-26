// The audit log: every admin view and action, newest first (roadmap V2).

import { useEffect, useState } from "react";
import { ErrorState, PageHeader, Pagination, Stack, Table, TableBody, TableCell, TableHead, TableHeaderCell, TableRow } from "hosanna-ui";
import { api, ApiError, count, type AuditList, when } from "./api";

export function Audit() {
  const [page, setPage] = useState(1);
  const [data, setData] = useState<AuditList | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    api<AuditList>("GET", `audit?page=${page}`).then(setData, (e) => setError(e instanceof ApiError ? e.message : "The server can't be reached."));
  }, [page]);
  const pages = data ? Math.max(1, Math.ceil(data.total / data.per_page)) : 1;
  return (
    <Stack gap={5}>
      <PageHeader title="Audit log" description={data ? `${count(data.total)} entries, this view among them` : undefined} />
      {error && <ErrorState title="The log didn't load" description={error} />}
      {data && (
        <Table density="compact">
          <TableHead>
            <TableRow>
              <TableHeaderCell>When</TableHeaderCell>
              <TableHeaderCell>Admin</TableHeaderCell>
              <TableHeaderCell>Did</TableHeaderCell>
              <TableHeaderCell>Account</TableHeaderCell>
              <TableHeaderCell>Details</TableHeaderCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {data.audit.map((l, i) => (
              <TableRow key={i}>
                <TableCell>{when(l.at)}</TableCell>
                <TableCell>{l.admin}</TableCell>
                <TableCell>{l.action.replace(/_/g, " ")}</TableCell>
                <TableCell>{l.account === null ? "" : <a href={`#/accounts/${l.account}`}>{l.account}</a>}</TableCell>
                <TableCell>{Object.keys(l.detail).length ? <code>{JSON.stringify(l.detail)}</code> : ""}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      )}
      {pages > 1 && <Pagination page={page} pageCount={pages} onPageChange={setPage} />}
    </Stack>
  );
}
