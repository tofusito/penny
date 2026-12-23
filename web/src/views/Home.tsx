import { api } from "../api";
import { Coin, Icon } from "../art";
import type { Month, NetWorth, Payment } from "../contract";
import { monthName, today } from "../format";
import { Amount, Empty, Failure, Loading, useLoad, type Ctx } from "../ui";
import { Hero, ToReview } from "./MonthView";
import { Row, type Opened } from "./payments";
import { GroupBar } from "./Wealth";

export function Home({ ctx, setOpen }: { ctx: Ctx; setOpen: (o: Opened) => void }) {
  const now = today().slice(0, 7);
  const month = useLoad(ctx, now, () => api<Month>("GET", `/month/${now}`));
  const worth = useLoad(ctx, "home-worth", () => api<NetWorth>("GET", "/networth?days=1"));
  const latest = useLoad(ctx, "latest", () => api<{ items: Payment[] }>("GET", "/payments"));
  const m = month.data, w = worth.data;
  return (
    <>
      <div className="title"><h1 tabIndex={-1}>Inicio</h1></div>
      <div className="home">
        <div className="summary">
          {month.error && <Failure text={month.error} retry={month.reload} />}
          {!m ? !month.error && <Loading /> : m.left_cents !== null && m.allowance_cents !== null ? (
            <a className="hero-link" href="#/mes"><Hero m={m} /><span className="link">Ver {monthName(m.month)}</span></a>
          ) : (
            <section className="setup"><h2>Este mes, sin cifra todavía</h2><p>Con tu nómina y el reparto verás cuánto te queda.</p><a className="btn pri" href="#/mes">Poner mi nómina</a></section>
          )}
          {worth.error && <Failure text={worth.error} retry={worth.reload} />}
          {!w ? !worth.error && <Loading /> : !w.accounts.some(a => !a.closed) ? (
            <section className="setup"><h2>Tu patrimonio</h2><p>Aún no hay cuentas. Añádelas para ver cuánto tienes en total.</p><a className="btn" href="#/patrimonio">Añadir cuentas</a></section>
          ) : (
            <a className="worth" href="#/patrimonio">
              <span className="worth-head"><span>Tu patrimonio</span><Icon of="right" /></span>
              <Amount cents={w.total_cents} />
              <GroupBar groups={w.groups} />
            </a>
          )}
        </div>
        <div className="side">
          {m && <ToReview m={m} />}
          <section aria-labelledby="latest">
            <h2 id="latest">Últimos pagos</h2>
            {latest.error && <Failure text={latest.error} retry={latest.reload} />}
            {!latest.data ? !latest.error && <Loading /> : latest.data.items.length
              ? <><ul className="rows">{latest.data.items.slice(0, 5).map(p => <Row key={p.id} p={p} date onOpen={p => setOpen({ mode: "view", p })} />)}</ul><a className="link" href="#/historial">Ver todo el historial</a></>
              : <Empty art={<Coin />} title="Aún no hay pagos"><p>Los del iPhone aparecen solos. Los de efectivo, apúntalos tú.</p><button className="btn pri" onClick={() => setOpen({ mode: "new" })}>Añadir un pago</button></Empty>}
          </section>
        </div>
      </div>
    </>
  );
}
