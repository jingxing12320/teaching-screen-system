import { apiFetch as fetch } from '../../../shared/request'
// 功能：大屏主页面（拉取数据并组织各组件展示）。
import { useEffect, useMemo, useState, useRef } from 'react'
import { API_BASE, fetchRender, fetchAllConfig, type Scope } from '../lib/api'
import type { RenderResponse, SpotlightItem, Project, ScreenDisplayMode, ScreenFixedConfig, VisualizationConfig, KPIMetric } from '../lib/types'

import Banner from '../widgets/Banner'
import LabSpotlight from '../widgets/LabSpotlight'
import KPI from '../widgets/KPI'
import MiddleSection from '../widgets/MiddleSection'
import Chart from '../widgets/Chart'
import ExcellentCarousel from '../widgets/ExcellentCarousel'
import ProjectList from '../widgets/ProjectList'
import ProjectStats from '../widgets/ProjectStats'
import StudentReservationModal from '../components/StudentReservationModal' // 把弹窗引进来
import ScrambleReservationModal from '../components/ScrambleReservationModal'
import LoginOverlay from '../components/LoginOverlay'
import Heatmap from '../widgets/Heatmap'; //把热力图组件请过来

// 🌟 核心引擎 1：系统图表配置全量字典
// 完美对齐管理端 VisualizationAdmin 的 CHART_OPTIONS
// 🌟 核心引擎 1：系统图表配置全量字典 (与后台 CHART_OPTIONS 完美对齐)
const CHART_DICTIONARY: Record<string, { title: string, type: string, dataKey: string }> = {
  // 对应 value: 'heatmap'
  'heatmap': { title: '实验室使用热力图', type: 'heatmap', dataKey: 'heatmapData' },

  // 对应 value: 'pie' (根据之前的 TS 报错，你的后端数据叫 projectStatusPie)
  'pie': { title: '项目状态分布', type: 'pie', dataKey: 'projectStatusPie' },

  // 对应 value: 'bar'
  'bar': { title: '实验室使用率对比', type: 'bar', dataKey: 'labUtilization' },

  // 对应 value: 'line' (根据之前的 TS 报错，你的后端数据叫 weeklyTrend)
  'line': { title: '时间趋势', type: 'line', dataKey: 'weeklyTrend' },

  // 对应 value: 'ranking' (根据之前的 TS 报错，你的后端数据叫 topProjects，排行榜通常用 bar 渲染)
  'ranking': { title: '热门项目', type: 'ranking', dataKey: 'topProjects' },

  // 对应 value: 'gauge'
  'gauge': { title: '课容量利用率', type: 'gauge', dataKey: 'gaugeData' },

  // 对应 value: 'teacher' (通常用柱状图 bar)
  'teacher': { title: '教师工作量分析', type: 'teacher', dataKey: 'teacherWorkload' },

  // 对应 value: 'donut'
  'donut': { title: '课程专业占比', type: 'donut', dataKey: 'courseMajorDistribution' },

  // 对应 value: 'stackedBar' (通常用堆叠的 bar)
  'stackedBar': { title: '课程-专业堆叠图', type: 'stackedBar', dataKey: 'courseMajorStacked' },

  // 对应 value: 'majorStackedBar'
  'majorStackedBar': { title: '专业-课程堆叠图', type: 'majorStackedBar', dataKey: 'majorCourseStacked' },

  // 对应 value: 'majorTrend'
  'majorTrend': { title: '专业活跃度趋势', type: 'majorTrend', dataKey: 'majorTrend' },

  // 对应 value: 'courseCoverage'
  'courseCoverage': { title: '课程覆盖度分析', type: 'courseCoverage', dataKey: 'courseCoverage' }
};

function normalizeMiddleCharts(payload: unknown): string[] {
  if (!payload || typeof payload !== 'object') return []

  const source = (payload as { middleCharts?: unknown }).middleCharts
  const charts = Array.isArray(source)
    ? source
    : source && typeof source === 'object'
      ? Object.values(source as Record<string, unknown>)
      : []

  return charts
    .map(chart => String(chart))
    .filter(chart => chart in CHART_DICTIONARY)
    .slice(0, 2)
}


export default function Screen() {
  const [data, setData] = useState<RenderResponse | null>(null)
  const [lab, setLab] = useState<'all' | number>('all')
  const [scope, setScope] = useState<Scope>('semester')
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [screenMode, setScreenMode] = useState<ScreenDisplayMode>('adaptive')
  const [screenFixedConfig, setScreenFixedConfig] = useState<ScreenFixedConfig>({ width: 1920, height: 1080, scale: 100 })
  const [visualizationConfig, setVisualizationConfig] = useState<VisualizationConfig | null>(null)
  const [windowHeight, setWindowHeight] = useState(window.innerHeight)
  const versionRef = useRef(-1)
  const [lastUpdated,setLastUpdated]=useState<number | null>(null)
  const [offline,setOffline]=useState(!navigator.onLine)
  const [showLogin,setShowLogin]=useState(false)
  const [projectListTitle, setProjectListTitle] = useState<string>('第1期训练营')
  const [isReservationOpen, setIsReservationOpen] = useState(false)
  const [isScrambleOpen, setIsScrambleOpen] = useState(false)
  const [isLoggedIn, setIsLoggedIn] = useState(false)
  const [activeChartKeys, setActiveChartKeys] = useState<string[]>(['bar', 'donut']);

  useEffect(() => {
    let active=true
    fetch('/api/auth/me').then(async response=>{
      if(!response.ok)return
      const user=await response.json()
      if(active && user.role==='student') {localStorage.setItem('studentId',user.id);localStorage.setItem('studentName',user.name);setIsLoggedIn(true)}
    }).catch(()=>{})
    const expired=()=>{setIsLoggedIn(false);setShowLogin(true);setIsReservationOpen(false);setIsScrambleOpen(false)}
    const disconnected=()=>setOffline(true)
    window.addEventListener('session-expired',expired)
    window.addEventListener('offline',disconnected)
    return ()=>{active=false;window.removeEventListener('session-expired',expired);window.removeEventListener('offline',disconnected)}
  },[])
  const remember = (value:RenderResponse) => {
    const timestamp=Date.now();setData(value);setLastUpdated(timestamp);setOffline(false);setError(null)
    try {localStorage.setItem(`screen:last:${lab}:${scope}`,JSON.stringify({value,timestamp}))} catch { /* Storage quota must not stop display. */ }
  }
  const loadMiddleCharts = async () => {
    try {
      const res = await fetch(`${API_BASE}/settings/config`)
      if (!res.ok) {
        console.error('❌ [动态大屏] 双图配置请求失败，状态码:', res.status)
        return
      }

      const json = await res.json()
      const charts = normalizeMiddleCharts(json)
      if (charts.length === 2) {
        setActiveChartKeys(charts)
      } else {
        console.warn('⚠️ [动态大屏] 双图配置无效，继续使用当前配置:', json)
      }
    } catch (error) {
      console.error('❌ [动态大屏] 拉取双图配置失败:', error)
    }
  }

  const labsOptions = useMemo(() => data?.heatmap?.labs ?? ['全部'], [data])

  // 实验室名称到 ID 的映射（来自热力图）。
  const labNameToId = useMemo(() => {
    const mapping: Record<string, number> = {}
    if (data?.heatmap?.labs) {
      // 跳过第一个“全部”。
      data.heatmap.labs.slice(1).forEach((labName, index) => {
        mapping[labName] = index + 1 // 实验室 ID 从 1 开始
      })
    }
    return mapping
  }, [data?.heatmap?.labs])

  // ID 到实验室名称的映射（来自热力图）。
  const labIdToName = useMemo(() => {
    const mapping: Record<number, string> = {}
    if (data?.heatmap?.labs) {
      // 跳过第一个“全部”。
      data.heatmap.labs.slice(1).forEach((labName, index) => {
        mapping[index + 1] = labName // 实验室 ID 从 1 开始
      })
    }
    return mapping
  }, [data?.heatmap?.labs])

  useEffect(() => {
    loadMiddleCharts()
  }, [])

  // 监听窗口大小变化。
  useEffect(() => {
    const handleResize = () => {
      setWindowHeight(window.innerHeight)
    }

    window.addEventListener('resize', handleResize)
    return () => window.removeEventListener('resize', handleResize)
  }, [])

  useEffect(() => {
    let mounted = true

    // 加载大屏显示配置（合并接口）。
    const loadScreenConfig = async () => {
      try {
        const allConfig = await fetchAllConfig()

        if (mounted) {
          //setScreenMode(allConfig.displayMode.mode)
          setScreenFixedConfig(allConfig.fixedConfig)
          setVisualizationConfig(allConfig.visualization)
          versionRef.current=allConfig.version.value
          setProjectListTitle(allConfig.projectListTitle || '第1期训练营')
        }
      } catch (error) {
        console.warn('Failed to load screen config:', error)
        if (mounted) {
          // 失败时使用默认配置。
          setScreenMode('adaptive')
          setScreenFixedConfig({ width: 1920, height: 1080, scale: 100 })
          setVisualizationConfig({
            kpi: {
              available: [
                "courseTotals",
                "attendance",
                "utilization",
                "projectCount",
                "participantCount",
                "labCount",
                "activeLabs",
                "completionRate",
                "totalPlannedAttendance",
                "totalClassHours",
                "totalCourses",
                "currentClassHours"
              ],
              selected: [
                "courseTotals",
                "attendance",
                "utilization"
              ]
            },
            middleSection: {
              mode: 'four-small' as const,
              largeChart: {
                type: 'heatmap',
                config: {}
              },
              smallCharts: {
                charts: [
                  { type: 'gauge', title: '课容量利用率' },
                  { type: 'teacher', title: '教师工作量分析' },
                  { type: 'line', title: '时间趋势' },
                  { type: 'ranking', title: '热门项目' }
                ]
              }
            }
          })
        }
      }
    }

    loadScreenConfig()

    // 加载数据（防抖 300ms）。
    const controller=new AbortController()
    try {const cached=JSON.parse(localStorage.getItem(`screen:last:${lab}:${scope}`)||'null');if(cached?.value){setData(cached.value);setLastUpdated(cached.timestamp)}}catch{}
    setLoading(true); setError(null)
    const timer = setTimeout(() => {
      fetchRender({ lab, scope, signal: controller.signal })
        .then(res => {
          if (mounted) {
            console.log('数据加载成功:', res.projectStats5y?.length || 0, '条统计记录')
            remember(res)
          }
        })
        .catch(e => {
          if (mounted) {
            console.error('数据加载失败:', e)
            setError(String(e));setOffline(true)
          }
        })
        .finally(() => { if (mounted) setLoading(false) })
    }, 300)

    return () => {
      mounted = false
      clearTimeout(timer)
      controller.abort()
    }
  }, [lab, scope])

  // Schedule the next poll after completion, so slow networks never overlap polls.
  useEffect(() => {
    let active=true, failures=0, lastRender=0, running=false
    let timer:ReturnType<typeof setTimeout>
    const controller=new AbortController()
    const poll=async()=>{
      if(running || !active)return
      running=true
      try {
        const allConfig=await fetchAllConfig(controller.signal)
        if(!active)return
        if(allConfig.version.value!==versionRef.current || Date.now()-lastRender>=60000){
          const dataRes=await fetchRender({lab,scope,signal:controller.signal})
          if(!active)return
          remember(dataRes);setVisualizationConfig(allConfig.visualization)
          await loadMiddleCharts()
          versionRef.current=allConfig.version.value;lastRender=Date.now()
        }
        failures=0;setOffline(false);setError(null)
      }catch(e){if(active){failures++;setOffline(true);setError('连接中断，保留最近数据并自动重试')}}
      finally {running=false;if(active){setLoading(false);timer=setTimeout(poll,Math.min(30000,5000*2**failures))}}
    }
    const reconnect=()=>{clearTimeout(timer); /* The next bounded poll will refresh safely. */ timer=setTimeout(poll,5000)}
    timer=setTimeout(poll,5000)
    window.addEventListener('online',reconnect)
    return ()=>{active=false;clearTimeout(timer);controller.abort();window.removeEventListener('online',reconnect)}
  },[lab,scope])

  const showBanner = useMemo(() => {
    if (!data?.banner) return false
    if (data.banner.visible === false) return false
    if (!data.banner.expiresAt) return true
    return Date.now() < new Date(data.banner.expiresAt).getTime()
  }, [data])

  return (
    <div
      className="bg-slate-950 text-slate-100"
      style={{
        ...(screenMode === 'fixed' ? {
          width: `${screenFixedConfig.width}px`,
          height: `${screenFixedConfig.height}px`,
          transform: `scale(${screenFixedConfig.scale / 100})`,
          transformOrigin: 'top left',
          overflow: 'hidden'
        } : {
          width: '100vw',
          height: '100vh',
          overflow: 'hidden',
          display: 'flex',
          flexDirection: 'column'
        })
      }}
    >
      {/* 🌟 防盗门逻辑：如果没有登录，就显示全屏登录框，挡住后面所有内容 */}
      {!isLoggedIn && showLogin && (
        <LoginOverlay onLoginSuccess={() => {setIsLoggedIn(true);setShowLogin(false)}} onClose={() => setShowLogin(false)} />
      )}

      {/* 如果登录了，才在右上角显示一句欢迎语（可选） */}
      {/* 🌟 完善的右上角用户面板 */}
      {isLoggedIn && (
        <div className="absolute top-4 right-4 z-[999] flex items-center gap-4">
          <div className="text-sky-400 font-bold text-sm bg-slate-800/50 px-3 py-1 rounded-full border border-sky-500/30">
            👤 欢迎, {localStorage.getItem('studentName') || localStorage.getItem('studentId')}
          </div>
          <button
            onClick={async () => {
              if (window.confirm('确定要退出登录吗？')) {
                const response=await fetch('/api/auth/logout',{method:'POST'});if(!response.ok)return;
                localStorage.removeItem('studentId');
                localStorage.removeItem('studentName');
                setIsLoggedIn(false); // 触发页面重新拦截
              }
            }}
            className="text-slate-400 hover:text-red-400 text-sm font-bold transition-colors cursor-pointer"
          >
            [ 退出登录 ]
          </button>
        </div>
      )}
      {showBanner && data?.banner && (
        <Banner
          content={data.banner.content}
          level={data.banner.level}
          scrollable={data.banner.scrollable}
          scrollTime={data.banner.scrollTime}
        />
      )}

      <main
        className="screen-container"
        style={{
          flex: 1,
          display: 'grid',
          // 关键修改：定义两行。第一行 auto（标题高），第二行 1fr（剩下的全是内容）
          gridTemplateColumns: '1fr 1.5fr 1.2fr',
          gridTemplateRows: 'auto 1fr',
          gap: '20px',
          padding: '20px',
          minHeight: 0
        }}
      >

        {/* --- 第一行：三个对齐的标题 (严格遵守 3 列) --- */}

        {/* 1. 左侧标题区 */}
        <div className="relative border-b border-slate-700 pb-2 m-0 flex justify-center items-center">
          <h2 className="text-2xl font-bold text-sky-400 tracking-wider m-0">常规实验安排</h2>
        </div>

        {/* 2. 中间标题区 */}
        <h2 className="text-2xl text-center font-bold text-amber-400 border-b border-slate-700 pb-2 m-0 tracking-wider">信息统计一览</h2>

        {/* 3. 右侧标题区 */}
        <h2 className="text-2xl text-center font-bold text-emerald-400 border-b border-slate-700 pb-2 m-0 tracking-wider">创意电子设计</h2>


        {/* --- 第二行：三个内容容器 (严格遵守 3 列) --- */}

        {/* 1. 左侧内容 (排课卡片) */}
        <div className="flex flex-col overflow-hidden">
          <div className="flex-1 overflow-auto">
            <LabSpotlight items={(data?.spotlight ?? []) as SpotlightItem[]} />
          </div>
        </div>

        {/* 2. 中间内容 (KPI和图表) */}
        <div className="flex flex-col gap-4 overflow-hidden">
          <div className="flex-shrink-0">
            <KPI data={data?.kpi} loading={loading} selectedMetrics={['involvedClasses', 'involvedMajors', 'attendance']} />
          </div>
          {/* 🌟 核心引擎 3：双图结构 (数据动态驱动渲染) */}
          <div className="flex-1 min-h-0 flex flex-row gap-4">

            {/* 魔法循环：只取 activeChartKeys 数组里的前 2 个暗号，死死守住两个坑位的排版！ */}
            {/* 🌟 核心引擎 3：双图结构 (终极多态渲染版) */}
            <div className="flex-1 min-h-0 flex flex-row gap-4">
              {activeChartKeys.slice(0, 2).map((chartKey, index) => {
                const config = CHART_DICTIONARY[chartKey];
                if (!config) return <div key={index} className="flex-1 bg-slate-900/60 rounded-2xl flex items-center justify-center text-slate-500">等待图表配置...</div>;

                // 🌟 魔法 1：拦截热力图，给它专属的 VIP 渲染通道
                if (config.type === 'heatmap') {
                  return (
                    <div key={index} className="flex-1 min-w-0 bg-slate-900/60 border border-white/10 rounded-2xl shadow-xl hover:border-white/20 transition-all duration-300">
                      <Heatmap
                        // 尝试读取真实的 heatmap 数据，读不到就给空数组兜底
                        matrix={data?.heatmap?.matrix || []}
                        labs={data?.heatmap?.labs || []}
                        selectedLab="all"
                        labIdToName={{}}
                        onChangeLab={() => { }}
                        scope="week"
                        onChangeScope={() => { }}
                        loading={false}
                      />
                    </div>
                  );
                }

                // 🌟 魔法 2：破解后端的“数组马甲”，精准提取真实数据
                const getRealData = () => {
                  const rawData = data?.chartData;
                  if (!rawData) return null;

                  switch (chartKey) {
                    case 'line': return rawData.weeklyTrend?.[0];
                    case 'ranking': return rawData.topProjects?.[0];
                    case 'teacher': return rawData.teacherWorkload?.[0];
                    case 'gauge': return rawData.gaugeData;
                    // 其他图表正常读取
                    default: return (rawData as any)[config.dataKey];
                  }
                };

                return (
                  <div key={index} className="flex-1 min-w-0 bg-slate-900/60 border border-white/10 rounded-2xl p-4 flex flex-col shadow-xl hover:border-white/20 transition-all duration-300 relative">
                    <h3 className="text-lg font-bold text-center text-slate-100 mb-2 tracking-wider">
                      {config.title}
                    </h3>
                    <div className="flex-1 min-h-0">
                      <Chart
                        type={config.type as any}
                        title=""
                        showInternalTitle={false}
                        data={getRealData()} // 👈 传入剥完壳的纯净数据
                        chartData={data?.chartData}
                      />
                    </div>
                  </div>
                );
              })}
            </div>

          </div>
          <div className="h-1/4">
            <ProjectStats stats={data?.projectStats5y ?? []} />
          </div>
        </div>
        {/* 3. 右侧内容 (项目列表和轮播图) */}
        <div className="flex flex-col gap-4 overflow-hidden bg-slate-900/40 rounded-2xl p-4 border border-white/5">
          <div className="flex-[3] min-h-0">
            <ProjectList items={(data?.projects ?? []) as Project[]} loading={loading} title={projectListTitle} />
          </div>
          <div className="flex-[2] min-h-0">
            <ExcellentCarousel items={(data?.excellent ?? []) as Project[]} />
          </div>
        </div>
        {/* 放在这里 👇 */}
        <StudentReservationModal
          isOpen={isReservationOpen}
          onClose={() => setIsReservationOpen(false)}
        />

        <ScrambleReservationModal isOpen={isScrambleOpen} onClose={() => setIsScrambleOpen(false)} />

        <div role="status" className="fixed bottom-1 left-2 text-xs text-slate-400 z-50">{offline ? '离线 · 展示最近数据' : '在线'} · 最后更新：{lastUpdated ? new Date(lastUpdated).toLocaleString() : '等待数据'}</div>
        {error && <div className="fixed bottom-4 right-4 text-red-400 bg-black/80 p-2 rounded">加载失败：{error}</div>}
      </main>

      {/* 🌟 右下角悬浮操作栏 (竖式贴边设计 - 精致小字号版) */}
      <div className="fixed bottom-32 right-0 z-[100] flex flex-col gap-4">

        {/* 📅 实验预约按钮 (蓝色) */}
        <button
          onClick={() => isLoggedIn ? setIsReservationOpen(true) : setShowLogin(true)}
          // 1. 整体字号由 text-lg 缩小为 text-sm
          // 2. 宽度 px-3 缩小为 px-2.5，高度 py-6 缩小为 py-5
          // 3. 内部间距 gap-3 缩小为 gap-2
          className="bg-gradient-to-l from-blue-600 to-sky-500 text-white font-bold text-sm px-1 py-2 rounded-l-xl shadow-[-5px_5px_20px_rgba(56,189,248,0.3)] hover:-translate-x-2 transition-transform duration-300 flex flex-col items-center gap-2 border-y border-l border-sky-400/50"
        >
          {/* 图标也从 text-xl 跟着缩小到 text-lg */}
          <span className="text-lg">📅</span>
          <span style={{ writingMode: 'vertical-rl', textOrientation: 'upright' }} className="tracking-widest">
            实验预约
          </span>
        </button>

        {/* ⚡ 补选抢课按钮 (橙色) */}
        <button
          onClick={() => isLoggedIn ? setIsScrambleOpen(true) : setShowLogin(true)}
          className="bg-gradient-to-l from-orange-600 to-red-500 text-white font-bold text-sm px-1 py-2 rounded-l-xl shadow-[-5px_5px_20px_rgba(249,115,22,0.3)] hover:-translate-x-2 transition-transform duration-300 flex flex-col items-center gap-2 border-y border-l border-orange-400/50"
        >
          <span className="text-lg">⚡</span>
          <span style={{ writingMode: 'vertical-rl', textOrientation: 'upright' }} className="tracking-widest">
            补选抢课
          </span>
        </button>

      </div>
    </div>
  )
}

function defaultMatrix() {
  // 生成 8x7 的 0 矩阵。
  return Array.from({ length: 8 }, () => Array.from({ length: 7 }, () => 0))
}

function SkeletonCardRows({ count }: { count: number }) {
  return (
    <div className="grid grid-rows-5 gap-3 h-full animate-pulse">
      {Array.from({ length: count }).map((_, i) => (
        <div key={i} className="rounded-2xl h-full bg-slate-800/40 border border-white/10" />
      ))}
    </div>
  )
}
