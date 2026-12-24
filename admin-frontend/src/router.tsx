import AccountsAdmin from './pages/AccountsAdmin'
import AuthGate from './components/AuthGate'
// 功能：管理端路由配置。
import { createBrowserRouter } from 'react-router-dom'
import TimetableAdmin from './pages/TimetableAdmin'
import ProjectsAdmin from './pages/ProjectsAdmin'
import GlobalAdmin from './pages/GlobalAdmin'
import VisualizationAdmin from './pages/VisualizationAdmin'
import ClassesAdmin from './pages/ClassesAdmin'
import UserGuide from './pages/UserGuide'
import App from './App'
import ReservationAdmin from './pages/ReservationAdmin'

export const router = createBrowserRouter([
  {
    path: '/',
    element: <AuthGate><App /></AuthGate>,
    children: [
      { index: true, element: <TimetableAdmin /> },
      { path: 'projects', element: <ProjectsAdmin /> },
      { path: 'classes', element: <ClassesAdmin /> },
      { path: 'global', element: <GlobalAdmin /> },
      { path: 'visualization', element: <VisualizationAdmin /> },
      { path: 'guide', element: <UserGuide /> },
      { path: 'reservation', element: <ReservationAdmin /> },
      { path: 'accounts', element: <AccountsAdmin /> },
    ]
  }
], { basename: '/admin' })