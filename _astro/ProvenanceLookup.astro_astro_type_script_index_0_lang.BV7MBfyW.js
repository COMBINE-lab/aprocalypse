var e=`aprocalypse_prov_gh_token`,t=document.getElementById(`prov-form`),n=document.getElementById(`prov-user`),r=document.getElementById(`prov-repo`),i=document.getElementById(`prov-submit`),a=document.getElementById(`prov-status`),o=document.getElementById(`prov-results`),s=document.getElementById(`prov-rate`),c=document.getElementById(`prov-token-toggle`),l=document.getElementById(`prov-token-panel`),u=document.getElementById(`prov-token-input`),d=document.getElementById(`prov-token-save`),f=document.getElementById(`prov-token-clear`),p=document.getElementById(`prov-token-status`),m=document.getElementById(`prov-bookmarklet`),h=null,g=`all`;function _(e){return e.replace(/&/g,`&amp;`).replace(/</g,`&lt;`).replace(/>/g,`&gt;`).replace(/"/g,`&quot;`).replace(/'/g,`&#39;`)}function v(e){if(!e)return null;try{let t=new URL(e.startsWith(`http`)?e:`https://${e}`);return t.protocol===`https:`||t.protocol===`http:`?t.toString():null}catch{return null}}function y(){try{return localStorage.getItem(e)||``}catch{return``}}function b(){y()?(p.textContent=`Token saved in this browser (GraphQL deep mode enabled).`,c.textContent=`GitHub token active (GraphQL mode)`):(p.textContent=`No token saved (using anonymous REST mode).`,c.textContent=`Optional GitHub token (GraphQL + 5,000 req/hr)`)}function x(e,t=!1){e?(a.hidden=!1,a.textContent=e,a.classList.toggle(`is-error`,t)):(a.hidden=!0,a.textContent=``,a.classList.remove(`is-error`))}function S(e,t){let n=e.get(`x-ratelimit-remaining`),r=e.get(`x-ratelimit-limit`);n&&r&&(s.hidden=!1,s.textContent=`${t} quota: ${n}/${r}`)}function C(e){let t=e.trim().replace(/^https?:\/\/github\.com\//i,``).replace(/^\/+|\/+$/g,``).split(`/`);return t.length>=2&&t[0]&&t[1]?{owner:t[0],name:t[1],full:`${t[0]}/${t[1]}`}:null}function w(e){let t=Date.now(),n=864e5,r=t-7*n,i=t-30*n,a=t-90*n,o=[...e.samples].sort((e,t)=>t.created_at.localeCompare(e.created_at)),s=0,c=0,l=0,u=new Set,d=new Set,f=new Set,p=0,m=0,h=0,g=[],_=0,v=0,y=0,b=new Map,x=[];for(let e of o){let t=Date.parse(e.created_at);if(Number.isNaN(t))continue;let n=e.repo_full_name.toLowerCase();if(e.primary_language&&b.set(e.primary_language,(b.get(e.primary_language)||0)+1),t>=r&&(s++,n&&u.add(n)),t>=i&&(c++,n&&(d.add(n),x.push({t,repo:n}))),t>=a){if(l++,n&&f.add(n),e.comments>0&&_++,typeof e.author_replied==`boolean`&&e.comments>0&&(v++,e.author_replied&&y++),e.merged||e.state===`merged`)p++;else if(e.state===`closed`){if(h++,e.closed_at){let n=Date.parse(e.closed_at);!Number.isNaN(n)&&n>=t&&g.push((n-t)/36e5)}}else m++}}x.sort((e,t)=>e.t-t.t);let S=0;for(let e=0;e<x.length;e++){let t=x[e].t+n,r=new Set;for(let n=e;n<x.length&&x[n].t<=t;n++)r.add(x[n].repo);r.size>S&&(S=r.size)}let C=p+h,w=C>0?p/C:null,T=null;if(g.length>0){g.sort((e,t)=>e-t);let e=Math.floor(g.length/2),t=g.length%2==0?(g[e-1]+g[e])/2:g[e];T=Math.round(t*10)/10}let E=l>0?_/l:null,D=v>=3?y/v:null,O=Array.from(b.entries()).sort((e,t)=>t[1]-e[1]).slice(0,5).map(([e])=>e),k=[],A=`https://github.com/pulls?q=is%3Apr+author%3A${encodeURIComponent(e.login)}`;if(e.target_repo){let t=e.target_repo;if(e.repo_merged_prs>=1?k.push({code:`RETURNING_CONTRIBUTOR`,label:e.repo_merged_prs===1?`1 prior merged PR in ${e.target_repo}`:`${e.repo_merged_prs} prior merged PRs in ${e.target_repo}`,level:`positive`,detail:`@${e.login} has ${e.repo_merged_prs} merged PR(s) and ${e.repo_closed_unmerged_prs} closed-unmerged PR(s) in ${e.target_repo}.`,url:`https://github.com/${t}/pulls?q=is%3Apr+author%3A${encodeURIComponent(e.login)}`}):k.push({code:`FIRST_TIME_CONTRIBUTOR`,label:`First-time contributor to ${e.target_repo}`,level:`neutral`,detail:`No prior merged PRs in this repository. Treat warmly—many scientific OSS fixes come from domain researchers opening their first PR.`}),e.org_merged_prs>=1&&e.repo_merged_prs===0){let t=e.target_repo.split(`/`)[0];k.push({code:`ORG_CONTRIBUTOR`,label:`${e.org_merged_prs} merged in ${t}`,level:`positive`,detail:`@${e.login} has ${e.org_merged_prs} merged PR(s) in other ${t} repositories.`,url:`https://github.com/pulls?q=org%3A${encodeURIComponent(t)}+is%3Apr+is%3Amerged+author%3A${encodeURIComponent(e.login)}`})}e.repo_closed_unmerged_prs>=3&&e.repo_merged_prs===0&&k.push({code:`REPEATED_UNMERGED_IN_REPO`,label:`${e.repo_closed_unmerged_prs} unmerged in ${e.target_repo}`,level:`caution`,detail:`@${e.login} has ${e.repo_closed_unmerged_prs} prior closed-unmerged PR(s) and 0 merged PRs in ${e.target_repo}.`,url:`https://github.com/${t}/pulls?q=is%3Apr+is%3Aunmerged+is%3Aclosed+author%3A${encodeURIComponent(e.login)}`})}if(w!==null&&C>=5){let e=Math.round(w*100);w>=.6?k.push({code:`STRONG_TRACK_RECORD`,label:`${e}% merge rate (${p} merged / 90d)`,level:`positive`,detail:`Across public repositories in the last 90 days: ${p} merged, ${h} closed unmerged (${e}%).`,url:A}):w<.25&&k.push({code:`LOW_CROSS_REPO_MERGE_RATE`,label:`${e}% merge rate (${p}/${C} merged)`,level:`caution`,detail:`In the last 90 days across public repos: ${p} merged vs ${h} closed unmerged (${e}%). Consider asking for verification evidence or a brief explanation.`,url:A})}if(s>=6&&u.size>=5||d.size>=10?k.push({code:`REPO_SPRAY_PATTERN`,label:u.size>=5?`${s} PRs across ${u.size} repos / 7d`:`${d.size} distinct repos / 30d`,level:`caution`,detail:`Broad multi-repository PR dispersion: ${s} PRs across ${u.size} distinct repo(s) in 7 days (${d.size} distinct repos in 30 days).`,url:A}):s>=8&&u.size>0&&u.size<=2&&k.push({code:`HIGH_VELOCITY_FOCUSED`,label:`${s} PRs in ${u.size} repo(s) / 7d`,level:`neutral`,detail:`High recent PR velocity (${s} PRs in 7 days) concentrated in ${u.size} repository(ies)—looks like focused sprint work rather than cross-repo spraying.`,url:A}),S>=5&&k.push({code:`BURST_SUBMISSIONS`,label:`${S} repos in 24h`,level:`caution`,detail:`Opened PRs across ${S} distinct repositories within a single 24-hour window in the last 30 days.`,url:A}),h>=4&&T!==null&&T<=6&&k.push({code:`FAST_UNMERGED_CLOSES`,label:`Median ${T.toFixed(1)}h to unmerged close`,level:`caution`,detail:`${h} recent PR(s) were closed without merge with a median lifespan of ${T.toFixed(1)} hour(s).`,url:A}),D!==null){let e=Math.round(D*100);D>=.6?k.push({code:`AUTHOR_ENGAGES_IN_REVIEWS`,label:`Replied on ${e}% of discussed PRs`,level:`positive`,detail:`Author actively replied in comments on ${e}% of their recent discussed PRs.`,url:A}):D<=.15&&k.push({code:`LOW_REVIEW_ENGAGEMENT`,label:`Replied on ${e}% of discussed PRs`,level:`caution`,detail:`Author rarely replied to comments on their recent discussed PRs (${e}%).`,url:A})}return e.account_age_days!==null&&e.account_age_days<30&&k.push({code:`NEW_GITHUB_ACCOUNT`,label:`Account age ${e.account_age_days}d`,level:`neutral`,detail:`GitHub account was created ${e.account_age_days} day(s) ago. New accounts are common for students and first-time open-source contributors.`,url:e.html_url}),e.public_repos!==null&&e.public_repos>=10&&k.every(e=>e.level!==`caution`)&&k.push({code:`ACTIVE_MAINTAINER`,label:`${e.public_repos} public repos`,level:`positive`,detail:`@${e.login} maintains ${e.public_repos} public GitHub repositories.`,url:e.html_url}),{...e,samples:o,prs_7d:s,prs_30d:c,prs_90d:l,distinct_repos_7d:u.size,distinct_repos_30d:d.size,distinct_repos_90d:f.size,merged_90d:p,open_90d:m,closed_unmerged_90d:h,cross_repo_merge_rate:w,median_close_hours_unmerged:T,burst_repos_24h:S,discussion_rate:E,author_reply_rate:D,top_languages:O,signals:k}}async function T(e,t){let n={Accept:`application/vnd.github+json`},r=`https://api.github.com/users/${encodeURIComponent(e)}`,i=`https://api.github.com/search/issues?q=is:pr+author:${encodeURIComponent(e)}&sort=created&order=desc&per_page=50`,a=[fetch(r,{headers:n}),fetch(i,{headers:n})];if(t){let r=`https://api.github.com/search/issues?q=repo:${encodeURIComponent(t.owner)}/${encodeURIComponent(t.name)}+is:pr+author:${encodeURIComponent(e)}&per_page=30`;a.push(fetch(r,{headers:n}))}let[o,s,c]=await Promise.all(a);if(S(s.headers,`Search API`),o.status===404)throw Error(`GitHub user "@${e}" was not found (HTTP 404).`);if(o.status===403||o.status===429||s.status===403||s.status===429)throw Error(`GitHub anonymous API rate limit reached (10 Search req/min per IP). Wait a minute or add an optional read-only GitHub token above.`);if(!o.ok)throw Error(`GitHub user lookup failed (HTTP ${o.status}).`);let l=await o.json(),u=s.ok?await s.json():{items:[]},d=(Array.isArray(u.items)?u.items:[]).map(e=>{let t=(e.repository_url||``).split(`/repos/`)[1]?.replace(/^\/+|\/+$/g,``)||``,n=!!e.pull_request?.merged_at;return{repo_full_name:t,number:Number(e.number||0),title:String(e.title||``),state:n?`merged`:e.state===`closed`?`closed`:`open`,merged:n,created_at:String(e.created_at||``),closed_at:e.closed_at?String(e.closed_at):null,comments:Number(e.comments||0),html_url:String(e.html_url||``)}}),f=0,p=0,m=0;if(t){if(c&&c.ok){let e=await c.json(),t=Array.isArray(e.items)?e.items:[];for(let e of t)e.pull_request?.merged_at?f++:e.state===`closed`&&p++}else for(let e of d)e.repo_full_name.toLowerCase()===t.full.toLowerCase()&&(e.merged?f++:e.state===`closed`&&p++);let e=`${t.owner.toLowerCase()}/`,n=t.full.toLowerCase();m=d.filter(t=>{let r=t.repo_full_name.toLowerCase();return r.startsWith(e)&&r!==n&&t.merged}).length}let h=Date.parse(l.created_at||``),g=Number.isNaN(h)?null:Math.max(0,Math.floor((Date.now()-h)/864e5));return w({login:String(l.login||e),display_name:l.name||null,avatar_url:l.avatar_url||null,html_url:l.html_url||`https://github.com/${e}`,bio:l.bio||null,company:l.company||null,blog:l.blog||null,public_repos:typeof l.public_repos==`number`?l.public_repos:null,followers:typeof l.followers==`number`?l.followers:null,orgs:[],account_age_days:g,target_repo:t?t.full:null,repo_merged_prs:f,repo_closed_unmerged_prs:p,org_merged_prs:m,mode:`anonymous-rest`,samples:d})}async function E(e,t,n){let r=await fetch(`https://api.github.com/graphql`,{method:`POST`,headers:{"Content-Type":`application/json`,Authorization:`Bearer ${n}`},body:JSON.stringify({query:`
      query($login: String!) {
        user(login: $login) {
          login
          name
          avatarUrl
          url
          bio
          company
          websiteUrl
          createdAt
          followers { totalCount }
          repositories(privacy: PUBLIC) { totalCount }
          organizations(first: 8) { nodes { login } }
          pullRequests(first: 50, orderBy: { field: CREATED_AT, direction: DESC }) {
            nodes {
              number
              title
              state
              merged
              createdAt
              closedAt
              url
              repository {
                nameWithOwner
                primaryLanguage { name }
                repositoryTopics(first: 5) { nodes { topic { name } } }
              }
              comments(first: 15) {
                totalCount
                nodes { author { login } }
              }
            }
          }
        }
      }
    `,variables:{login:e}})});if(S(r.headers,`GraphQL`),r.status===401)throw Error(`Saved GitHub token was rejected (HTTP 401). Update or clear it above.`);if(!r.ok)throw Error(`GitHub GraphQL query failed (HTTP ${r.status}).`);let i=await r.json();if(i.errors?.length&&!i.data?.user)throw Error(i.errors[0].message||`GitHub user "@${e}" not found.`);let a=i.data?.user;if(!a)throw Error(`GitHub user "@${e}" not found.`);let o=String(a.login||e).toLowerCase(),s=(a.pullRequests?.nodes||[]).map(e=>{let t=!!e.merged,n=(e.comments?.nodes||[]).some(e=>String(e.author?.login||``).toLowerCase()===o);return{repo_full_name:String(e.repository?.nameWithOwner||``),number:Number(e.number||0),title:String(e.title||``),state:t?`merged`:e.state===`CLOSED`?`closed`:`open`,merged:t,created_at:String(e.createdAt||``),closed_at:e.closedAt?String(e.closedAt):null,comments:Number(e.comments?.totalCount||0),author_replied:n,primary_language:e.repository?.primaryLanguage?.name||null,topics:(e.repository?.repositoryTopics?.nodes||[]).map(e=>e?.topic?.name).filter(Boolean),html_url:String(e.url||``)}}),c=0,l=0,u=0;if(t){let r=`https://api.github.com/search/issues?q=repo:${encodeURIComponent(t.owner)}/${encodeURIComponent(t.name)}+is:pr+author:${encodeURIComponent(e)}&per_page=30`,i=await fetch(r,{headers:{Accept:`application/vnd.github+json`,Authorization:`Bearer ${n}`}});if(i.ok){let e=await i.json(),t=Array.isArray(e.items)?e.items:[];for(let e of t)e.pull_request?.merged_at?c++:e.state===`closed`&&l++}let a=`${t.owner.toLowerCase()}/`,o=t.full.toLowerCase();u=s.filter(e=>{let t=e.repo_full_name.toLowerCase();return t.startsWith(a)&&t!==o&&e.merged}).length}let d=Date.parse(a.createdAt||``),f=Number.isNaN(d)?null:Math.max(0,Math.floor((Date.now()-d)/864e5));return w({login:String(a.login||e),display_name:a.name||null,avatar_url:a.avatarUrl||null,html_url:a.url||`https://github.com/${e}`,bio:a.bio||null,company:a.company||null,blog:a.websiteUrl||null,public_repos:typeof a.repositories?.totalCount==`number`?a.repositories.totalCount:null,followers:typeof a.followers?.totalCount==`number`?a.followers.totalCount:null,orgs:(a.organizations?.nodes||[]).map(e=>String(e.login)).filter(Boolean),account_age_days:f,target_repo:t?t.full:null,repo_merged_prs:c,repo_closed_unmerged_prs:l,org_merged_prs:u,mode:`token-graphql`,samples:s})}function D(e){let t=Date.now(),n=Array.from({length:13},()=>({merged:0,open:0,closed:0}));for(let r of e){let e=Date.parse(r.created_at);if(Number.isNaN(e))continue;let i=Math.floor((t-e)/6048e5);if(i<0||i>=13)continue;let a=12-i;r.merged||r.state===`merged`?n[a].merged++:r.state===`closed`?n[a].closed++:n[a].open++}let r=Math.max(1,...n.map(e=>e.merged+e.open+e.closed));return`<div class="prov-spark" aria-label="Weekly PR activity over the last 13 weeks">${n.map((e,t)=>{let n=e.merged+e.open+e.closed,i=12-t,a=i===0?`This week: ${e.merged} merged, ${e.open} open, ${e.closed} closed`:`${i}w ago: ${e.merged} merged, ${e.open} open, ${e.closed} closed`,o=e.merged/r*100,s=e.open/r*100,c=e.closed/r*100;return`<div class="prov-spark-col" title="${_(a)}">${n===0?``:`<div class="prov-bar-merged" style="height:${o}%"></div><div class="prov-bar-open" style="height:${s}%"></div><div class="prov-bar-closed" style="height:${c}%"></div>`}</div>`}).join(``)}</div>`}function O(e){h=e,o.hidden=!1;let t=e.merged_90d+e.open_90d+e.closed_unmerged_90d,n=v(e.blog),r=new Map;for(let t of e.samples){if(!t.repo_full_name)continue;let e=r.get(t.repo_full_name)||{merged:0,open:0,closed:0,total:0};t.merged||t.state===`merged`?e.merged++:t.state===`closed`?e.closed++:e.open++,e.total++,r.set(t.repo_full_name,e)}let i=Array.from(r.entries()).sort((e,t)=>t[1].total-e[1].total),a=e.samples.filter(e=>g===`all`||e.state===g),s=e.signals.length===0?`<p class="prov-muted" style="margin:0;font-size:0.85rem;">No notable provenance signals triggered in the recent public window.</p>`:`<div class="prov-signals">${e.signals.map(e=>`
          <div class="prov-signal level-${_(e.level)}">
            <div>
              <div class="prov-signal-label">${_(e.label)}</div>
              <div class="prov-signal-detail">${_(e.detail)}</div>
            </div>
            ${e.url?`<a class="prov-signal-link" href="${_(e.url)}" target="_blank" rel="noreferrer">Verify ↗</a>`:``}
          </div>`).join(``)}</div>`,c=t>0?`
      <div class="prov-bar">
        ${e.merged_90d>0?`<div class="prov-bar-merged" style="width:${e.merged_90d/t*100}%"></div>`:``}
        ${e.open_90d>0?`<div class="prov-bar-open" style="width:${e.open_90d/t*100}%"></div>`:``}
        ${e.closed_unmerged_90d>0?`<div class="prov-bar-closed" style="width:${e.closed_unmerged_90d/t*100}%"></div>`:``}
      </div>
      <div class="prov-bar-legend">
        <span style="color:#10b981;">${e.merged_90d} merged</span>
        <span style="color:#06b6d4;">${e.open_90d} open</span>
        <span style="color:#f59e0b;">${e.closed_unmerged_90d} closed unmerged</span>
        ${e.cross_repo_merge_rate===null?``:`<span>Merge rate: <strong>${Math.round(e.cross_repo_merge_rate*100)}%</strong></span>`}
      </div>`:`<p class="prov-muted" style="margin:0;font-size:0.85rem;">No public pull requests opened in the last 90 days.</p>`;o.innerHTML=`
      <section class="prov-card">
        <div class="prov-profile">
          <div class="prov-profile-left">
            ${e.avatar_url?`<img class="prov-avatar" src="${_(e.avatar_url)}" alt="${_(e.login)}" />`:``}
            <div>
              <div class="prov-profile-name">
                <span>${_(e.display_name||`@${e.login}`)}</span>
                <a href="${_(e.html_url)}" target="_blank" rel="noreferrer" style="font-family:var(--sl-font-mono);font-size:0.85rem;">@${_(e.login)} ↗</a>
                <span class="prov-mode-badge">${e.mode===`token-graphql`?`GraphQL Deep Mode`:`Anonymous REST`}</span>
              </div>
              ${e.bio?`<p class="prov-bio">${_(e.bio)}</p>`:``}
              <div class="prov-meta">
                ${e.account_age_days===null?``:`<span>Account age: ${e.account_age_days}d</span>`}
                ${e.public_repos===null?``:`<span>${e.public_repos} public repos</span>`}
                ${e.company?`<span>${_(e.company)}</span>`:``}
                ${n?`<a href="${_(n)}" target="_blank" rel="noreferrer">${_(e.blog||``)}</a>`:``}
                ${e.orgs.length>0?`<span>Orgs: ${e.orgs.map(_).join(`, `)}</span>`:``}
                ${e.top_languages.length>0?`<span>Languages: ${e.top_languages.map(_).join(`, `)}</span>`:``}
              </div>
            </div>
          </div>
          <button type="button" class="prov-btn prov-btn-ghost" id="prov-copy-link">Copy lookup URL</button>
        </div>
      </section>

      <section class="prov-card">
        <h3 class="prov-section-title">Observable Signals (${e.signals.length})</h3>
        ${s}
      </section>

      <section class="prov-card">
        <h3 class="prov-section-title">90-Day Public PR Outcomes &amp; Dispersion (last ${e.samples.length} public PRs sampled)</h3>
        ${c}
        ${D(e.samples)}
        <div class="prov-stats-grid">
          <div class="prov-stat">
            <div class="prov-stat-k">7d PRs / Distinct Repos</div>
            <div class="prov-stat-v">${e.prs_7d} / ${e.distinct_repos_7d}</div>
          </div>
          <div class="prov-stat">
            <div class="prov-stat-k">30d Distinct Repos</div>
            <div class="prov-stat-v">${e.distinct_repos_30d}</div>
          </div>
          <div class="prov-stat">
            <div class="prov-stat-k">Max 24h Repo Burst</div>
            <div class="prov-stat-v">${e.burst_repos_24h}</div>
          </div>
          <div class="prov-stat">
            <div class="prov-stat-k">Median Unmerged Life</div>
            <div class="prov-stat-v">${e.median_close_hours_unmerged===null?`—`:`${e.median_close_hours_unmerged.toFixed(1)}h`}</div>
          </div>
          ${e.author_reply_rate===null?e.discussion_rate===null?``:`<div class="prov-stat">
                    <div class="prov-stat-k">PRs with Discussion</div>
                    <div class="prov-stat-v">${Math.round(e.discussion_rate*100)}%</div>
                  </div>`:`<div class="prov-stat">
                  <div class="prov-stat-k">Author Review Reply Rate</div>
                  <div class="prov-stat-v">${Math.round(e.author_reply_rate*100)}%</div>
                </div>`}
        </div>
      </section>

      ${i.length>0?`<section class="prov-card">
              <h3 class="prov-section-title">Repositories Touched (${i.length})</h3>
              <div class="prov-repo-chips">
                ${i.map(([t,n])=>`
                  <a class="prov-repo-chip" href="https://github.com/${_(t)}/pulls?q=is%3Apr+author%3A${encodeURIComponent(e.login)}" target="_blank" rel="noreferrer">
                    <span>${_(t)}</span>
                    <span class="prov-muted">(${n.merged}m/${n.open}o/${n.closed}c)</span>
                  </a>`).join(``)}
              </div>
            </section>`:``}

      <section class="prov-card">
        <div class="prov-filter-row">
          <h3 class="prov-section-title" style="margin:0;">Recent Public PRs (${a.length})</h3>
          <div class="prov-filters">
            ${[`all`,`merged`,`open`,`closed`].map(e=>`<button type="button" class="prov-filter-btn ${g===e?`is-active`:``}" data-filter="${e}">${e===`closed`?`Closed unmerged`:e[0].toUpperCase()+e.slice(1)}</button>`).join(``)}
          </div>
        </div>
        ${a.length===0?`<p class="prov-muted" style="margin:0;font-size:0.84rem;">No PRs match this filter in the recent sample.</p>`:`<div class="prov-pr-list">${a.slice(0,30).map(e=>`
              <a class="prov-pr-row" href="${_(e.html_url)}" target="_blank" rel="noreferrer">
                <span class="prov-pr-main">
                  <span class="prov-pr-state s-${_(e.state)}">${_(e.state)}</span>
                  <span class="prov-pr-repo">${_(e.repo_full_name)}#${e.number}</span>
                  <span class="prov-pr-title">${_(e.title)}</span>
                </span>
                <span class="prov-pr-right">${e.comments} cmt · ${_(e.created_at.slice(0,10))}</span>
              </a>`).join(``)}</div>`}
      </section>
    `;let l=document.getElementById(`prov-copy-link`);l?.addEventListener(`click`,async()=>{try{await navigator.clipboard.writeText(window.location.href),l.textContent=`Copied!`,setTimeout(()=>{l.textContent=`Copy lookup URL`},2e3)}catch{}}),o.querySelectorAll(`[data-filter]`).forEach(e=>{e.addEventListener(`click`,()=>{g=e.dataset.filter||`all`,h&&O(h)})})}async function k(e,t){let n=e.trim().replace(/^@/,``);if(!n)return;let r=C(t),a=new URL(window.location.href);a.searchParams.set(`user`,n),r?a.searchParams.set(`repo`,r.full):a.searchParams.delete(`repo`),window.history.replaceState({},``,a.toString()),g=`all`,i.disabled=!0,o.hidden=!0,x(`Fetching public GitHub provenance for @${n}...`,!1);try{let e=y(),t=e?await E(n,r,e):await T(n,r);x(null),O(t)}catch(e){x(e instanceof Error?e.message:`Lookup failed`,!0)}finally{i.disabled=!1}}var A=`${window.location.origin}${window.location.pathname}`;m.href=`javascript:(function(){var m=location.pathname.match(/^\\/([^/]+\\/[^/]+)\\/pull\\//);var a=document.querySelector('.gh-header-meta .author, a[data-hovercard-type="user"].author');var u=a?a.textContent.trim():prompt('GitHub username to inspect:');if(!u)return;var q='?user='+encodeURIComponent(u)+(m?'&repo='+encodeURIComponent(m[1]):'');window.open(${JSON.stringify(A)}+q,'_blank');})();`,t.addEventListener(`submit`,e=>{e.preventDefault(),k(n.value,r.value)}),document.querySelectorAll(`[data-example-user]`).forEach(e=>{e.addEventListener(`click`,()=>{n.value=e.dataset.exampleUser||``,r.value=e.dataset.exampleRepo||``,k(n.value,r.value)})}),c.addEventListener(`click`,()=>{l.hidden=!l.hidden,l.hidden||(u.value=y())}),d.addEventListener(`click`,()=>{let t=u.value.trim();t?localStorage.setItem(e,t):localStorage.removeItem(e),b()}),f.addEventListener(`click`,()=>{localStorage.removeItem(e),u.value=``,b()}),b();var j=new URLSearchParams(window.location.search),M=j.get(`user`),N=j.get(`repo`)||``;M&&(n.value=M,r.value=N,k(M,N));