  import { Controller, Post, Get, Param, HttpCode, Body, Query } from '@nestjs/common';
import { ReservationService } from './reservation.service';

@Controller('reservations')
export class ReservationController {
  constructor(private readonly reservationService: ReservationService) {}

  /**
   * 🎲 管理员手动触发：结束第一轮海选并执行智能摇号
   * 接口地址: POST /api/reservations/:id/settle
   */
  @Post(':id/vote')
  async vote(@Param('id') activityId: number, @Body() body: any) {
    // 🌟 透视眼 3：看后端到底接到了什么破烂包裹
    console.log("👉 [后端控制器] 接收到的完整 Body:", body);

    // 🌟 核心容错：不管前端发来的包裹是叫 slots、slotIds 还是 slotKeys，统统接住！
    const realSlotsArray = body.slots || body.slotIds || body.slotKeys || [];

    if (realSlotsArray.length === 0) {
       console.log("⚠️ [后端警告] 提取到的票数数组为空！");
    }

    const result = await this.reservationService.submitStudentVotes(activityId, body.studentId, realSlotsArray);
    return { success: true, data: result };
  }

  /**
   * 📝 学生端提交投票接口
   * 接口地址: POST /api/reservations/:id/vote
   */
  @Post(':id/vote')
  @HttpCode(200)
  async submitVote(
    @Param('id') activityId: number,
    @Body('studentId') studentId: string, // 接收前端传来的学号
    @Body('slots') slots: string[]        // 接收前端传来的时间段数组
  ) {
    const result = await this.reservationService.submitStudentVotes(activityId, studentId, slots);
    
    return {
      success: true,
      data: result,
    };
  }

  /**
   * ⚡ 学生端：第二轮抢课秒杀接口
   * 接口地址: POST /reservations/:id/scramble
   */
  @Post(':id/scramble')
  @HttpCode(200)
  async scramble(
    @Param('id') activityId: number,
    @Body('studentId') studentId: string,
    @Body('slotId') slotId: number
  ) {
    const result = await this.reservationService.scrambleForSlot(activityId, studentId, slotId);
    return { success: true, data: result };
  }

  /**
   * 📊 管理端：获取上岸名单
   * 接口地址: GET /reservations/:id/records
   */
  @Get(':id/records')
  async getRecords(@Param('id') activityId: number) {
    const records = await this.reservationService.getRecords(activityId);
    return { success: true, data: records };
  }

  /**
   * 🛑 管理端：结束整个排课活动
   * 接口地址: POST /reservations/:id/end
   */
  @Post(':id/end')
  @HttpCode(200)
  async endActivity(@Param('id') activityId: number) {
    const result = await this.reservationService.endActivity(activityId);
    return { success: true, data: result };
  }

  /**
   * 🚀 管理端：发布全新排课
   * 接口地址: POST /reservations/create
   */
  @Post('create')
  @HttpCode(201)
  async createActivity(
    @Body('title') title: string,
    @Body('capacity') capacity: number,
    @Body('slots') slots: string[]
  ) {
    const result = await this.reservationService.createActivity(title, capacity, slots);
    return { success: true, data: result };
  }

  /**
   * 📢 学生端：大屏拉取最新排课数据的接口
   * 接口地址: GET /reservations/current
   */
  @Get('current')
  async getCurrentActivity() {
    const result = await this.reservationService.getCurrentActivity();
    return { success: true, data: result };
  }

  /**
   * 📢 学生端：获取第二轮抢课真实数据
   * 接口地址: GET /reservations/scramble/slots
   */
  @Get('scramble/slots')
  async getScrambleSlots() {
    const result = await this.reservationService.getScrambleSlots();
    return { success: true, data: result };
  }

  // ==========================================
  // 🔐 账号与登录系统接口
  // ==========================================

  /**
   * 🏭 极客后门：一键初始化 50 个测试账号
   * 接口地址: GET /reservations/init-students
   */
  @Get('init-students')
  async initStudents() {
    const result = await this.reservationService.initTestStudents();
    return { success: true, data: result };
  }

  /**
   * 🚪 学生大屏登录接口
   * 接口地址: POST /reservations/login
   */
  @Post('login')
  @HttpCode(200)
  async login(
    @Body('studentId') studentId: string,
    @Body('password') password: string
  ) {
    const result = await this.reservationService.login(studentId, password);
    return { success: true, data: result };
  }

  /**
   * 📢 学生端：查询我的第一轮摇号结果
   * 接口地址: GET /reservations/:id/result?studentId=xxx
   */
  @Get(':id/result')
  async getMyResult(@Param('id') activityId: number, @Query('studentId') studentId: string) {
    const result = await this.reservationService.getStudentResult(activityId, studentId);
    return { success: true, data: result };
  }
  /**
   * 📢 教师端：一键智能摇号并进入第二轮
   */
  @Post(':id/settle')
  async settleLottery(@Param('id') activityId: number) {
    // 调用 Service 里的摇号算法（假设你的方法名叫 settleFirstRound 或类似名字）
    const result = await this.reservationService.settleRoundOneAndDrawLottery(activityId);
    return { success: true, data: result };
  }
}