import { Injectable, BadRequestException } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository, In } from 'typeorm';
// 👇 就是这 4 行！告诉系统这几个表从哪里找 👇
import { ReservationActivity } from './entities/reservation-activity.entity';
import { TimeSlot } from './entities/time-slot.entity';
import { StudentVote } from './entities/student-vote.entity';
import { ReservationRecord } from './entities/reservation-record.entity';
import { Student } from './entities/student.entity';

@Injectable()
export class ReservationService {
  constructor(
    @InjectRepository(ReservationActivity) private activityRepo: Repository<ReservationActivity>,
    @InjectRepository(TimeSlot) private timeSlotRepo: Repository<TimeSlot>,
    @InjectRepository(StudentVote) private voteRepo: Repository<StudentVote>,
    @InjectRepository(ReservationRecord) private recordRepo: Repository<ReservationRecord>,
    @InjectRepository(Student) private studentRepo: Repository<Student>,
  ) { }

  /**
   * 🚀 核心：结算第一轮，选出 Top 5 并进行摇号抽签
   */
  async settleRoundOneAndDrawLottery(activityId: number) {
    const activity = await this.activityRepo.findOne({ where: { id: activityId } });
    if (!activity || activity.status !== 'ROUND1_VOTING') {
      throw new BadRequestException('当前活动状态不正确，无法结算！');
    }

    const slots = await this.timeSlotRepo.find({ where: { activity: { id: activityId } } });
    // 👇 🌟 新增：如果是第一轮，额外统计每个时间段当前的投票人数
    if (activity.status === 'ROUND1_VOTING') {
      for (const slot of slots) {
        // 去 Vote 表里数一数，有多少人投了这个时间段
        const voteCount = await this.voteRepo.count({ where: { timeSlot: { id: slot.id } } });
        // 动态挂载到返回的数据里
        (slot as any).voteCount = voteCount;
      }
    }
    const votes = await this.voteRepo.find({
      where: { timeSlot: { activity: { id: activityId } } },
      relations: ['timeSlot']
    });

    // 1. 统计每个时间段的得票数
    const slotVoteMap = new Map<number, number>();
    slots.forEach(s => slotVoteMap.set(s.id, 0));
    votes.forEach(v => {
      slotVoteMap.set(v.timeSlot.id, (slotVoteMap.get(v.timeSlot.id) || 0) + 1);
    });

    // 按票数从高到低排序
    const sortedSlots = slots.map(slot => ({
      slot,
      voteCount: slotVoteMap.get(slot.id) || 0
    })).sort((a, b) => b.voteCount - a.voteCount);

    // 🌟 新增防御机制 1：如果老师开放的时间段总数 <= 5 个，全员晋级，不需要判断第5/6名平票！
    let top5Slots = [];
    if (sortedSlots.length <= 5) {
      top5Slots = sortedSlots.map(s => s.slot);
    } else {
      // 如果超过 5 个，才去检查第 5 名和第 6 名是否平票
      if (sortedSlots[4].voteCount > 0 && sortedSlots[4].voteCount === sortedSlots[5].voteCount) {
        activity.status = 'PENDING_ADMIN';
        await this.activityRepo.save(activity);
        return { message: '出现平票：第5名和第6名票数相同，请管理员手动裁决！' };
      }
      top5Slots = sortedSlots.slice(0, 5).map(s => s.slot);
    }

    // 标记胜出的时间段
    for (const s of slots) {
      s.isTop5 = top5Slots.some(top => top.id === s.id);
      await this.timeSlotRepo.save(s);
    }

    // 🌟 新增防御机制 2：如果没有人投票，直接进入第二轮抢课，跳过摇号！
    if (votes.length === 0) {
      activity.status = 'ROUND2_SCRAMBLE';
      await this.activityRepo.save(activity);
      return { message: '第一轮无人投票，已直接全额保留名额进入第二轮！', luckyCount: 0 };
    }

    // 2. 开始核心摇号洗牌算法（Fisher-Yates 洗牌）
    let luckyCount = 0;
    // (遍历胜出的 top5Slots 进行摇号的逻辑，和你之前的一样)
    for (const topSlot of top5Slots) {
      const votersForThisSlot = votes.filter(v => v.timeSlot.id === topSlot.id);

      // 打乱投票者顺序
      for (let i = votersForThisSlot.length - 1; i > 0; i--) {
        const j = Math.floor(Math.random() * (i + 1));
        [votersForThisSlot[i], votersForThisSlot[j]] = [votersForThisSlot[j], votersForThisSlot[i]];
      }

      // 选出中签者
      for (const vote of votersForThisSlot) {
        if (topSlot.currentBooked >= activity.capacityPerSlot) break; // 满了就停

        // 检查这个学生是不是在别的时间段已经中签了
        const alreadyWon = await this.recordRepo.findOne({
          where: { activity: { id: activityId }, studentId: vote.studentId }
        });

        if (!alreadyWon) {
          // 记录上岸
          const newRecord = this.recordRepo.create({
            activity,
            studentId: vote.studentId,
            timeSlot: topSlot,
            method: 'LOTTERY'
          });
          await this.recordRepo.save(newRecord);

          topSlot.currentBooked += 1;
          luckyCount += 1;
        }
      }
      await this.timeSlotRepo.save(topSlot);
    }

    // 3. 摇号结束，进入第二轮
    activity.status = 'ROUND2_SCRAMBLE';
    await this.activityRepo.save(activity);

    return {
      message: '第一轮结算并摇号成功！已开启第二轮补选！',
      luckyCount: luckyCount
    };
  }

  /**
   * 📝 学生端：提交第一轮志愿（绝对防刷版）
   * @param activityId 活动ID
   * @param studentId 学号 (目前测试阶段由前端传过来)
   * @param slotKeys 学生选中的时间段数组，例如 ['周一-1', '周三-3']
   */
  async submitStudentVotes(activityId: number, studentId: string, slotIds: any[]) {
    // 1. 检查活动状态
    const activity = await this.activityRepo.findOne({ where: { id: activityId } });
    if (!activity || activity.status !== 'ROUND1_VOTING') {
      throw new BadRequestException('不在第一轮投票阶段，无法提交志愿！');
    }

    // 2. 无情删掉旧投票（支持学生修改志愿）
    await this.voteRepo.delete({
      studentId: studentId,
      activity: { id: activityId }
    });

    // 3. 存入新投票
    const newVotes = [];
    if (slotIds && slotIds.length > 0) {
      for (const slotId of slotIds) {
        const timeSlot = await this.timeSlotRepo.findOne({ where: { id: slotId } });
        if (!timeSlot) throw new BadRequestException(`找不到时间段 ${slotId}`);

        const vote = this.voteRepo.create({
          activity: activity,
          studentId: studentId,
          timeSlot: timeSlot
        });
        newVotes.push(vote);
      }
      // 批量保存这几票
      await this.voteRepo.save(newVotes);
    }

    // 👇 🌟 终极杀招：强制同步数据库的 voteCount 物理字段！
    // 不管学生是新增了投票，还是撤销了投票，我们把这次活动的所有课表都重新数一遍，写进物理数据库里！
    const allSlots = await this.timeSlotRepo.find({ where: { activity: { id: activityId } } });
    for (const slot of allSlots) {
      // 去投票表里数真实的行数
      const realCount = await this.voteRepo.count({ where: { timeSlot: { id: slot.id } } });
      // 强制更新到课表的 voteCount 字段中
      await this.timeSlotRepo.update(slot.id, { voteCount: realCount });
    }

    return {
      message: '志愿提交成功！已覆盖旧数据。',
      count: newVotes.length
    };
  }

  /**
   * ⚡ 第二轮：学生拼手速抢课（捡漏）
   * @param activityId 活动ID
   * @param studentId 学号
   * @param slotId 学生想抢的时间段ID
   */
  /**
   * 📢 第二轮抢课核心逻辑（自带防重复、防超卖原子锁）
   */
  async scrambleForSlot(activityId: number, studentId: string, slotId: number) {
    const numericActivityId = Number(activityId);
    const numericSlotId = Number(slotId);
    if (!Number.isFinite(numericActivityId) || !Number.isFinite(numericSlotId)) {
      throw new BadRequestException('请求参数非法，无法抢课');
    }

    const activity = await this.activityRepo.findOne({ where: { id: numericActivityId } });
    if (!activity) {
      throw new BadRequestException('找不到该排课活动');
    }
    if (activity.status !== 'ROUND2_SCRAMBLE') {
      throw new BadRequestException('当前不在第二轮抢课阶段');
    }

    // 1. 防重复雷达：绝不允许一个人占两个坑！
    const existRecord = await this.recordRepo.findOne({
      where: { activity: { id: numericActivityId }, studentId: studentId }
    });
    if (existRecord) {
      throw new BadRequestException('⚠️ 您已经成功预约到实验课了，请把机会留给别人！');
    }

    // 🌟 2. 终极原子锁（Optimistic Locking）：直接用 SQL 强行扣减库存！
    // 这句话的意思是：给我把 currentBooked 加 1，但前提是它必须小于活动配置的容量！
    const updateResult = await this.timeSlotRepo
      .createQueryBuilder()
      .update(TimeSlot)
      .set({ currentBooked: () => "currentBooked + 1" })
      .where("id = :id", { id: numericSlotId })
      .andWhere("activityId = :activityId", { activityId: numericActivityId })
      .andWhere("isTop5 = :isTop5", { isTop5: true })
      .andWhere("currentBooked < :capacity", { capacity: activity.capacityPerSlot })
      .execute();

    // 如果 affected 是 0，说明要么没这个课，要么不在 Top5，要么已经满员。
    if (updateResult.affected === 0) {
      throw new BadRequestException('手慢了！该时间段名额已被抢空！');
    }

    // 3. 扣减库存成功！说明你抢到了，马上发录取通知书（写入记录表）
    const targetSlot = await this.timeSlotRepo.findOne({
      where: { id: numericSlotId, activity: { id: numericActivityId }, isTop5: true },
    });
    if (!targetSlot) {
      throw new BadRequestException('目标时间段不存在或不允许抢课');
    }

    const newRecord = this.recordRepo.create({
      activity: activity,
      timeSlot: targetSlot,
      studentId: studentId,
      method: 'SCRAMBLE' // 标记他是通过第二轮捡漏进来的
    });
    await this.recordRepo.save(newRecord);

    return { message: `抢课成功！实验时间：${targetSlot.periodStr}` };
  }

  // ==========================================
  // 🌟 管理端核心功能 (A: 闭环与看板 & B: 发布)
  // ==========================================

  /**
   * 📊 A功能：获取最终成功选上课的学生名单
   */
  async getRecords(activityId: number) {
    // 连表查询，把学生信息和对应的时间段一起查出来
    return await this.recordRepo.find({
      where: { activity: { id: activityId } },
      relations: ['timeSlot'],
      order: { createdAt: 'DESC' } // 按上岸时间倒序排列
    });
  }

  /**
   * 🛑 A功能：彻底结束第二轮，关闭整个排课活动
   */
  async endActivity(activityId: number) {
    const activity = await this.activityRepo.findOne({ where: { id: activityId } });
    if (!activity) throw new BadRequestException('找不到该排课活动');

    activity.status = 'COMPLETED';
    await this.activityRepo.save(activity);

    return { message: '🎉 排课活动已彻底结束，所有通道已关闭！' };
  }

  /**
   * 🚀 B功能：老师发布真实的全新排课任务
   */
  async createActivity(title: string, capacity: number, slotsStr: string[]) {
    // 1. 创建新活动（默认直接进入第一轮投票状态）
    const newActivity = this.activityRepo.create({
      title: title,
      capacityPerSlot: capacity,
      status: 'ROUND1_VOTING'
    });
    const savedActivity = await this.activityRepo.save(newActivity);

    // 2. 根据老师勾选的时间段，真实创建对应的空课表
    const timeSlots = slotsStr.map(str => {
      return this.timeSlotRepo.create({
        activity: savedActivity,
        periodStr: str,
        dayOfWeek: 1 // 真实开发中可以根据 str 截取，这里为了演示简化
      });
    });
    await this.timeSlotRepo.save(timeSlots);

    return {
      message: '✅ 新排课任务发布成功！',
      activityId: savedActivity.id
    };
  }

  /**
   * 📢 学生端：获取当前最新发布的排课任务及它的时间段
   */
  async getCurrentActivity() {
    // 1. 找最新创建的那个排课活动（换成 find 加上 take: 1）
    const activities = await this.activityRepo.find({
      order: { id: 'DESC' },
      take: 1 // 强制只拿第一条（最新的一条）
    });

    // 取出数组里的第一个元素
    const activity = activities[0];

    if (!activity) {
      return { activity: null, slots: [] };
    }

    // 2. 查出老师为这个活动勾选的所有时间段 (这部分保持不变)
    const slots = await this.timeSlotRepo.find({
      where: { activity: { id: activity.id } },
      order: { id: 'ASC' }
    });

    return {
      activity: activity,
      slots: slots
    };
  }

  /**
   * 📢 学生端：获取第二轮抢课的真实 Top 5 课表及库存
   */
  async getScrambleSlots() {
    // 1. 找最新的排课活动
    const activities = await this.activityRepo.find({
      order: { id: 'DESC' },
      take: 1
    });
    const activity = activities[0];

    if (!activity) return { activity: null, slots: [] };

    // 2. 查出这个活动里，在第一轮中胜出（被标记为 Top 5）的时间段
    const slots = await this.timeSlotRepo.find({
      where: { activity: { id: activity.id }, isTop5: true },
      order: { id: 'ASC' }
    });

    return { activity, slots };
  }

  // ==========================================
  // 🔐 账号与登录系统
  // ==========================================

  /**
   * 🏭 一键生成 50 个测试学生账号
   */
  async initTestStudents() {
    const count = await this.studentRepo.count();
    if (count > 0) {
      return { message: `数据库里已经有 ${count} 个学生账号了，无需重复生成！` };
    }

    const students = [];
    for (let i = 1; i <= 50; i++) {
      // 生成 20260001 到 20260050 的学号
      const id = `2026${String(i).padStart(4, '0')}`;
      students.push(
        this.studentRepo.create({
          studentId: id,
          name: `测试学生${i}号`,
          password: '123456' // 初始密码全设为 123456
        })
      );
    }
    await this.studentRepo.save(students);
    return { message: '🎉 成功生成 50 个测试账号！学号：20260001~20260050，密码：123456' };
  }

  /**
   * 🚪 学生登录校验
   */
  async login(studentId: string, password: string) {
    const student = await this.studentRepo.findOne({ where: { studentId } });
    if (!student) {
      throw new BadRequestException('找不到该学号，请检查是否输入正确！');
    }
    if (student.password !== password) {
      throw new BadRequestException('密码错误，请重试！');
    }

    // 登录成功，把姓名脱敏或者直接返回给前端展示
    return {
      message: '登录成功！',
      student: { studentId: student.studentId, name: student.name }
    };
  }

  /**
   * 📢 学生端：查询指定学生在某次排课中是否中签
   */
  async getStudentResult(activityId: number, studentId: string) {
    const record = await this.recordRepo.findOne({
      where: { activity: { id: activityId }, studentId: studentId },
      relations: ['timeSlot'] // 把时间段的信息一起带出来
    });
    return record; // 如果中签了，返回记录；没中签，返回 null
  }
}