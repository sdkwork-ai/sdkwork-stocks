import { useEffect, useMemo, useState } from "react";

import {
  formatBps,
  formatCompactMinor,
  formatMinor,
  loadBars,
  loadMarket,
  type BarPoint,
  type MarketCode,
  type MarketRow,
} from "../services/stocks";

const WATCHLIST_KEY = "sdkwork.stocks.watchlist.v1";

function readWatchlist(): string[] {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(WATCHLIST_KEY) ?? "[]");
    return Array.isArray(parsed) ? parsed.filter((value): value is string => typeof value === "string") : [];
  } catch {
    return [];
  }
}

const MARKETS: Array<{ value: "" | MarketCode; label: string }> = [
  { value: "", label: "全部市场" },
  { value: "CN_A", label: "A 股" },
  { value: "HK", label: "港股" },
  { value: "US", label: "美股" },
];

function Sparkline({ bars }: { bars: BarPoint[] }) {
  const points = useMemo(() => {
    if (bars.length < 2) return "";
    const values = bars.map((bar) => Number(bar.closeMinor) / 100);
    const min = Math.min(...values);
    const max = Math.max(...values);
    const span = max - min || 1;
    return values
      .map((value, index) => {
        const x = (index / (values.length - 1)) * 100;
        const y = 28 - ((value - min) / span) * 26;
        return `${x.toFixed(2)},${y.toFixed(2)}`;
      })
      .join(" ");
  }, [bars]);

  if (!points) {
    return <div className="sparkline empty">暂无日线</div>;
  }
  return (
    <svg className="sparkline" viewBox="0 0 100 30" role="img" aria-label="最近日线收盘走势">
      <polyline points={points} fill="none" stroke="currentColor" strokeWidth="1.2" />
    </svg>
  );
}

export default function MarketPage() {
  const [market, setMarket] = useState<"" | MarketCode>("");
  const [query, setQuery] = useState("");
  const [submittedQuery, setSubmittedQuery] = useState("");
  const [rows, setRows] = useState<MarketRow[]>([]);
  const [selected, setSelected] = useState<MarketRow | null>(null);
  const [bars, setBars] = useState<BarPoint[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [watchlist, setWatchlist] = useState<string[]>(readWatchlist);
  const [watchOnly, setWatchOnly] = useState(false);

  useEffect(() => {
    try {
      localStorage.setItem(WATCHLIST_KEY, JSON.stringify(watchlist));
    } catch {
      // Storage can be unavailable in private mode; the in-memory list still works.
    }
  }, [watchlist]);

  const visibleRows = watchOnly ? rows.filter((row) => watchlist.includes(row.id)) : rows;

  function toggleWatch(id: string) {
    setWatchlist((current) =>
      current.includes(id) ? current.filter((value) => value !== id) : [...current, id],
    );
  }

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError("");
    loadMarket(market || undefined, submittedQuery)
      .then((next) => {
        if (!cancelled) {
          setRows(next);
          setSelected((current) => next.find((row) => row.id === current?.id) ?? next[0] ?? null);
        }
      })
      .catch((reason: unknown) => {
        if (!cancelled) {
          setError(reason instanceof Error ? reason.message : "行情加载失败");
          setRows([]);
        }
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [market, submittedQuery]);

  useEffect(() => {
    if (!selected) {
      setBars([]);
      return;
    }
    let cancelled = false;
    loadBars(selected.id)
      .then((next) => {
        if (!cancelled) setBars(next);
      })
      .catch(() => {
        if (!cancelled) setBars([]);
      });
    return () => {
      cancelled = true;
    };
  }, [selected]);

  return (
    <div className="app">
      <header className="topbar">
        <div className="brand">
          <span className="mark">S</span>
          <div>
            <strong>SDKWork Stocks</strong>
            <span>全市场行情浏览器</span>
          </div>
        </div>
        <form
          className="search"
          onSubmit={(event) => {
            event.preventDefault();
            setSubmittedQuery(query);
          }}
        >
          <label htmlFor="market">市场</label>
          <select
            id="market"
            value={market}
            onChange={(event) => setMarket(event.target.value as "" | MarketCode)}
          >
            {MARKETS.map((item) => (
              <option key={item.value} value={item.value}>
                {item.label}
              </option>
            ))}
          </select>
          <label className="sr-only" htmlFor="query">
            搜索代码或 ISIN
          </label>
          <input
            id="query"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="输入代码 / ISIN，如 600519、AAPL"
            autoComplete="off"
          />
          <button type="submit">搜索</button>
        </form>
      </header>

      <main id="main" className="layout">
        <section className="panel list-panel" aria-labelledby="list-title">
          <div className="panel-head">
            <h1 id="list-title">证券列表</h1>
            <div className="list-actions">
              <label className="watch-toggle">
                <input
                  type="checkbox"
                  checked={watchOnly}
                  onChange={(event) => setWatchOnly(event.target.checked)}
                />
                只看自选（{watchlist.length}）
              </label>
              <span className="muted">{loading ? "加载中…" : `${visibleRows.length} 条`}</span>
            </div>
          </div>
          {error ? (
            <div className="error" role="alert">
              {error}
            </div>
          ) : null}
          <div className="table-wrap">
            <table>
              <thead>
                <tr>
                  <th scope="col" aria-label="自选" />
                  <th scope="col">代码</th>
                  <th scope="col">市场</th>
                  <th scope="col">最新价</th>
                  <th scope="col">涨跌幅</th>
                  <th scope="col">总市值</th>
                </tr>
              </thead>
              <tbody>
                {visibleRows.map((row) => (
                  <tr
                    key={row.id}
                    className={selected?.id === row.id ? "selected" : undefined}
                    onClick={() => setSelected(row)}
                  >
                    <td className="watch-cell">
                      <button
                        type="button"
                        className={`star ${watchlist.includes(row.id) ? "active" : ""}`}
                        aria-label={`${watchlist.includes(row.id) ? "移出" : "加入"}自选：${row.ticker}`}
                        aria-pressed={watchlist.includes(row.id)}
                        onClick={(event) => {
                          event.stopPropagation();
                          toggleWatch(row.id);
                        }}
                      >
                        ★
                      </button>
                    </td>
                    <td>
                      <button type="button" className="ticker" onClick={() => setSelected(row)}>
                        {row.ticker}
                      </button>
                    </td>
                    <td>{row.marketCode}</td>
                    <td>{formatMinor(row.lastPriceMinor, row.currencyCode)}</td>
                    <td className={row.changeBps !== null && row.changeBps < 0 ? "down" : "up"}>
                      {formatBps(row.changeBps)}
                    </td>
                    <td>{formatCompactMinor(row.totalMarketCapMinor)}</td>
                  </tr>
                ))}
                {!loading && visibleRows.length === 0 && !error ? (
                  <tr>
                    <td colSpan={6} className="empty">
                      {watchOnly ? "自选为空，点击 ★ 添加" : "没有匹配的证券"}
                    </td>
                  </tr>
                ) : null}
              </tbody>
            </table>
          </div>
        </section>

        <aside className="panel detail-panel" aria-labelledby="detail-title">
          <div className="panel-head">
            <h2 id="detail-title">{selected ? selected.ticker : "选择证券"}</h2>
            <span className="muted">
              {selected ? `${selected.marketCode} · ${selected.boardCode || "—"}` : "—"}
            </span>
          </div>
          {selected ? (
            <>
              <div className="quote">
                <div>
                  <span className="label">最新价</span>
                  <strong>{formatMinor(selected.lastPriceMinor, selected.currencyCode)}</strong>
                </div>
                <div>
                  <span className="label">涨跌幅</span>
                  <strong className={selected.changeBps !== null && selected.changeBps < 0 ? "down" : "up"}>
                    {formatBps(selected.changeBps)}
                  </strong>
                </div>
                <div>
                  <span className="label">总市值</span>
                  <strong>{formatCompactMinor(selected.totalMarketCapMinor)}</strong>
                </div>
              </div>
              <Sparkline bars={bars} />
              <p className="muted small">
                数据：{selected.asOf ?? "—"}；价格为货币最小单位，涨跌幅为 bps。
              </p>
            </>
          ) : (
            <p className="muted">从左侧列表选择一家公司查看行情。</p>
          )}
        </aside>
      </main>

      <footer className="footer">
        <span>公开行情由 sdkwork-stocks Open API 提供</span>
        <span>仅供研究，不构成投资建议</span>
      </footer>
    </div>
  );
}


